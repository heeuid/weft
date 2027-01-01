//! Regression tests of what weft does on screen, through the real App (see
//! testkit.rs): each one is a feature or a bug that was fixed, so a later
//! change that breaks it fails here. docs/regression.md lists them all.

use crate::testkit::Harness;
use egui::{Event, Key, Modifiers};
use serde_json::json;

const ALT: Modifiers = Modifiers { alt: true, ctrl: false, shift: false, mac_cmd: false, command: false };
const ALT_SHIFT: Modifiers = Modifiers { alt: true, ctrl: false, shift: true, mac_cmd: false, command: false };
const CTRL_SHIFT: Modifiers = Modifiers { alt: false, ctrl: true, shift: true, mac_cmd: false, command: true };
const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

/// Alt+1…8 go to that tab, Alt+9 to the last; Ctrl+Tab and Ctrl+Shift+Tab
/// step, wrapping.
#[test]
fn tab_keys() {
    let mut h = Harness::new(json!({}));
    h.command("new_tab");
    h.command("new_tab");
    assert_eq!((h.app.win.tabs.len(), h.app.win.active_tab), (3, 2));
    h.key(Key::Num1, ALT);
    assert_eq!(h.app.win.active_tab, 0, "Alt+1");
    h.key(Key::Num9, ALT);
    assert_eq!(h.app.win.active_tab, 2, "Alt+9: the last");
    h.key(Key::Num2, ALT);
    assert_eq!(h.app.win.active_tab, 1, "Alt+2");
    h.key(Key::Tab, CTRL_SHIFT);
    assert_eq!(h.app.win.active_tab, 0, "Ctrl+Shift+Tab");
    h.key(Key::Tab, CTRL_SHIFT);
    assert_eq!(h.app.win.active_tab, 2, "wraps to the last");
    h.key(Key::Tab, CTRL);
    assert_eq!(h.app.win.active_tab, 0, "Ctrl+Tab wraps to the first");
}

/// Ctrl+Shift+X arrives as a Cut event (no key event): it still opens copy mode.
#[test]
fn copy_mode_key_arrives_as_cut() {
    let mut h = Harness::new(json!({}));
    let pane = h.app.active_pane_id().unwrap();
    // What egui-winit sends for it: a Cut, the modifiers held, no key event.
    let input = egui::RawInput { events: vec![Event::Cut], modifiers: CTRL_SHIFT, ..Default::default() };
    let app = &mut h.app;
    let _ = h.ctx.run(input, |ctx| app.frame(ctx));
    h.frames(1);
    assert!(h.app.model.panes[&pane].copy.is_some(), "copy mode is on");
}

/// The palette after a short result list ("theme"), closed and opened again:
/// full height again, and starting at the top (it reopened 3-8 rows tall,
/// scrolled to where it was).
#[test]
fn palette_reopens_full_height_at_the_top() {
    let mut h = Harness::new(json!({}));
    h.command("palette");
    h.type_text("theme");
    h.frames(2);
    h.key(Key::Escape, Modifiers::NONE);
    h.command("palette");
    h.frames(2);
    assert!(h.shows("New tab (same host)"), "starts at the top");
    for row in ["Go to the last tab", "Split down", "Focus mode"] {
        assert!(h.shows(row), "\"{row}\" fits: the list is tall again");
    }
    // By group, each under its heading. Typed, no groups: the best match
    // first.
    let (tabs, panes) = (h.at_exact("Tabs and windows").y, h.at_exact("Panes").y);
    assert!(tabs < h.at("New tab (same host)").y && h.at("Go to the last tab").y < panes && panes < h.at("Split right").y);
    assert!(h.shows("Go to tab 1 (and 2 to 8") && !h.shows("Go to tab 2"), "one for the eight");
    h.type_text("tab 6");
    h.frames(2);
    assert!(!h.has("Panes") && h.shows("Go to tab 6"));
    let row = h.find("Go to tab 6").unwrap();
    assert!(h.texts.iter().filter(|t| (t.1.left() - row.left()).abs() < 2.0 && t.1.bottom() > tabs).all(|t| t.1.top() >= row.top()), "the first row");
    h.key(Key::Escape, Modifiers::NONE);
    // Down goes over a heading, from a group's last to the next one's
    // first, and what is marked is what is run.
    h.command("palette");
    h.frames(2);
    let tabs = h.texts.iter().filter(|(_, r)| r.center().y > tabs && r.center().y < panes && (r.left() - h.find("New tab (same host)").unwrap().left()).abs() < 2.0).count();
    for _ in 0..tabs {
        h.key(Key::ArrowDown, Modifiers::NONE);
    }
    let was = h.app.win.pane_rects.len();
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(3);
    assert_eq!(h.app.win.pane_rects.len(), was + 1, "Split right, the first of Panes");
}

/// Removing a key in Keyboard shortcuts leaves every row where it was.
#[test]
fn keys_window_rows_hold_still() {
    let mut h = Harness::new(json!({}));
    h.command("keys");
    h.frames(2);
    let next_before = h.at("Connect to host…").y;
    let row_y = h.at("New tab (same host)").y;
    // The × of New tab's key: a "×" drawn on that row.
    let cross = h.texts.iter().filter(|(t, r)| t == "\u{00d7}" && (r.center().y - row_y).abs() < 10.0).map(|(_, r)| r.center()).next().expect("a key chip with ×");
    h.click(cross);
    h.frames(2);
    assert!(h.app.model.settings.keys.get("new_tab").is_some_and(|k| k.keys().is_empty()), "the key was removed");
    assert!(h.shows("no key"));
    assert_eq!(h.at("Connect to host…").y, next_before, "the next row did not move");
}

/// Dialogs fit a small window (Help ran off a 900 px window's edge).
#[test]
fn dialogs_fit_a_small_window() {
    let mut h = Harness::new(json!({}));
    h.size = egui::vec2(900.0, 520.0);
    for (cmd, title) in [("help", "Help"), ("keys", "Keyboard shortcuts"), ("privacy", "Privacy"), ("serial", "Serial console")] {
        h.command(cmd);
        h.frames(3);
        let r = h.find(title).unwrap_or_else(|| panic!("{title} is open"));
        assert!(r.left() >= 0.0 && r.right() <= 900.0 && r.top() >= -1.0, "{title} title inside the window: {r:?}");
        let widest = h.texts.iter().map(|(_, r)| r.right()).fold(0.0_f32, f32::max);
        assert!(widest <= 900.0 + 1.0, "{title}: nothing drawn past the right edge ({widest})");
        h.key(Key::Escape, Modifiers::NONE);
        // Windows close with their own button; a fresh harness per dialog is overkill.
        h.app.win.help = None;
        h.app.win.keys_window = None;
        h.app.model.records_window = None;
        h.app.win.serial_dialog = None;
        h.frames(2);
    }
}

/// A newer weft appearing lights the restart button in the status bar.
#[test]
fn a_newer_weft_offers_a_restart() {
    let mut h = Harness::new(json!({}));
    let built = h.dir.join("weft-new.exe");
    std::fs::write(&built, b"new").unwrap();
    h.app.model.update.newer_at = Some(built);
    h.app.model.update.started_at = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    h.app.model.update.checked = std::time::Instant::now() - std::time::Duration::from_secs(60);
    h.frames(2);
    assert!(h.app.model.update.ready);
    assert!(h.shows("new weft"), "the status bar button");
}

/// The editor: unsaved mark, Save → "✓ saved", typing clears it; Copy → "✓
/// copied"; Rich / Source is one button; Read mode keeps markdown rendered.
#[test]
fn editor_marks_buttons_and_read_mode() {
    let mut h = Harness::new(json!({"sidebar": false}));
    let file = h.dir.join("note.md");
    std::fs::write(&file, "# Title\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nsome *text*\n").unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.shows("Rich") && h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)), "opened and read");
    h.frames(2);
    let i = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
    // One view button.
    assert!(h.shows("Rich \u{21c4}") && !h.shows("Source \u{21c4}"));
    h.click_text("Rich \u{21c4}");
    assert!(h.shows("Source \u{21c4}") && !h.app.win.editor.tabs[i].rich);
    h.click_text("Source \u{21c4}");
    assert!(h.app.win.editor.tabs[i].rich);
    // Unsaved, saved, typing again.
    h.app.model.docs[h.app.win.editor.tabs[i].doc].text.push_str("more\n");
    h.app.model.docs[h.app.win.editor.tabs[i].doc].dirty = true;
    h.frames(2);
    assert!(h.shows("\u{25cf} unsaved"));
    h.click_text("Save");
    assert!(h.wait_for(20.0, |h| h.shows("\u{2713} saved")), "saved mark");
    assert!(std::fs::read_to_string(&file).unwrap().ends_with("more\n"));
    // Copy: the whole file when nothing is selected.
    h.click_text("Copy");
    assert!(h.shows("\u{2713} copied"));
    // Read mode: a click in the table leaves it rendered (its cells are
    // drawn one by one; with the cursor on it, it would show its source).
    let cell = |h: &Harness| h.texts.iter().find(|(t, _)| t == "2").map(|(_, r)| r.center());
    h.click_text("Read");
    assert!(h.app.win.editor.tabs[i].read);
    let at = cell(&h).unwrap_or_else(|| panic!("the table is rendered, a cell of its own: {:?}", h.texts));
    h.click(at);
    h.frames(2);
    assert!(cell(&h).is_some(), "the table stays rendered");
    // And nothing typed changes the file.
    let before = h.app.model.docs[h.app.win.editor.tabs[i].doc].text.clone();
    h.type_text("zzz");
    assert_eq!(h.app.model.docs[h.app.win.editor.tabs[i].doc].text, before, "read mode takes no typing");
}

/// A serial port that isn't there: the tab says so, in weft's words on
/// every system (on Linux and macOS it was the OS's "No such file or
/// directory"); the status bar names it.
#[test]
fn serial_tab_explains_a_missing_port() {
    let port = if cfg!(windows) { "COM99" } else { "/dev/ttyWEFT99" };
    let mut h = Harness::new(json!({}));
    h.app.open_serial("local", port, 115_200);
    h.frames(3);
    let id = h.app.active_pane_id().unwrap();
    let err = h.app.model.panes[&id].spawn_error.clone().unwrap_or_default();
    assert_eq!(err, format!("{port}: no such port"));
    assert!(h.shows(&format!("serial {port}")), "the status bar");
    assert!(h.app.model.settings.profiles.iter().any(|p| p.name == port), "kept as a host, for the session");
}

/// A port of this PC its user may not open (Linux, macOS: not in its
/// group) is opened through the bridge, which says why and how to be let
/// in for good, and asks to open it with sudo (the password asked in the
/// tab). (A file nobody may read stands for the port; root may open
/// anything, so not as root.)
#[cfg(unix)]
#[test]
fn a_port_you_may_not_open_asks_for_sudo() {
    let mut h = Harness::new(json!({}));
    let port = h.dir.join("ttyWEFTDENIED");
    std::fs::write(&port, "").unwrap();
    std::fs::set_permissions(&port, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    if std::fs::OpenOptions::new().read(true).write(true).open(&port).is_ok() {
        return; // root: it may open anything
    }
    let port = port.display().to_string();
    h.app.open_serial("local", &port, 115_200);
    let id = h.app.active_pane_id().unwrap();
    let screen = |h: &Harness| h.app.model.panes.get(&id).map(|p| p.term.lines_text(p.term.first_line(), p.term.end_line())).unwrap_or_default();
    assert!(h.wait_for(30.0, |h| screen(h).contains("Open it with sudo now?")), "asked: {:?} {}", h.app.model.panes[&id].spawn_error, screen(&h));
    assert!(screen(&h).contains("cannot open"), "said why");
    assert!(h.app.model.panes[&id].spawn_error.is_none(), "not an error: the bridge runs");
}

/// An image in a tab behind another gives its texture back.
#[test]
fn hidden_images_leave_the_gpu() {
    let mut h = Harness::new(json!({}));
    let png = h.dir.join("dot.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255])).save(&png).unwrap();
    let txt = h.dir.join("a.txt");
    std::fs::write(&txt, "hello").unwrap();
    let (png, txt) = (png.display().to_string().replace('\\', "/"), txt.display().to_string().replace('\\', "/"));
    h.app.open_file("local", &png, 1);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().any(|t| h.app.model.docs[t.doc].path == png && t.image.has_texture())), "shown: on the GPU");
    h.app.open_file("local", &txt, 1);
    h.frames(3);
    let img = h.app.win.editor.tabs.iter().find(|t| h.app.model.docs[t.doc].path == png).unwrap();
    assert!(!img.image.has_texture(), "behind another tab: unloaded");
}

/// An SVG opens as a picture, as a png does; one button turns to its source
/// and back, what is typed there shows in the picture, zooming draws it
/// again, Ctrl+S saves from either. A place in it opens the source.
#[test]
fn an_svg_is_a_picture_and_its_source() {
    let mut h = Harness::new(json!({"sidebar": false}));
    let file = h.dir.join("logo.svg");
    let draw = |w: u32, color: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"20\"><rect width=\"{w}\" height=\"20\" fill=\"{color}\"/></svg>\n");
    std::fs::write(&file, draw(40, "red")).unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 0);
    let tab = |h: &Harness| h.app.win.editor.tabs.iter().position(|t| h.app.model.docs[t.doc].path == path).unwrap();
    let wide = |h: &Harness| h.app.win.editor.tabs[tab(h)].svg.pixels_wide();
    assert!(h.wait_for(30.0, |h| wide(h) == Some(40)), "drawn: {:?}", h.texts);
    h.frames(2);
    assert!(h.shows("Picture \u{21c4}") && h.shows("40 \u{00d7} 20") && !h.shows("<rect"), "a picture: {:?}", h.texts);
    assert!(!h.has("Find") && !h.has("Read"), "nothing to find or read in a picture");
    // Bigger: drawn again at that size. (The + beside 1:1: there are others.)
    let row = h.at_exact("1:1");
    let plus = h.texts.iter().filter(|(t, r)| t == "+" && (r.center().y - row.y).abs() < 6.0 && r.center().x > row.x).map(|(_, r)| r.center()).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    h.click(plus);
    assert!(h.wait_for(30.0, |h| wide(h) == Some(50)), "zoomed: {:?}", wide(&h));
    h.click_text("1:1");
    // Its source, and what is typed there.
    h.click_text("Picture \u{21c4}");
    h.frames(2);
    assert!(h.shows("Source \u{21c4}") && h.shows("<rect") && h.has("Find"), "the source: {:?}", h.texts);
    let i = tab(&h);
    let doc = h.app.win.editor.tabs[i].doc;
    h.app.model.docs[doc].text = draw(60, "blue");
    h.app.model.docs[doc].dirty = true;
    h.click_text("Source \u{21c4}");
    assert!(h.wait_for(30.0, |h| wide(h) == Some(60)), "as edited, not saved yet: {:?}", wide(&h));
    h.frames(2);
    assert!(h.shows("\u{25cf} unsaved"));
    h.key(Key::S, CTRL);
    assert!(h.wait_for(20.0, |h| !h.app.model.docs[doc].dirty), "saved from the picture");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), draw(60, "blue"));
    // Broken: said, and mended in the source.
    h.app.model.docs[doc].text = "<svg".into();
    assert!(h.wait_for(30.0, |h| h.shows("can't show this image")), "said: {:?}", h.texts);
    assert!(h.shows("Picture \u{21c4}"), "the way to its source stays");
    h.app.model.docs[doc].text = draw(30, "red");
    assert!(h.wait_for(30.0, |h| wide(h) == Some(30)), "mended");
    // Behind another tab: off the GPU, and back.
    let txt = h.dir.join("a.txt");
    std::fs::write(&txt, "hello").unwrap();
    h.app.open_file("local", &txt.display().to_string().replace('\\', "/"), 1);
    h.frames(3);
    assert_eq!(wide(&h), None, "hidden: unloaded");
    // A place in it, its first line too: the source, there.
    h.app.open_file("local", &path, 1);
    h.frames(3);
    assert!(h.shows("Source \u{21c4}") && h.shows("<rect"), "line 1: {:?}", h.texts);
    // Half merged: its source until settled.
    let i = tab(&h);
    h.app.win.editor.tabs[i].rich = true;
    h.app.model.docs[doc].text = format!("<<<<<<< ours\n{}=======\n{}>>>>>>> theirs\n", draw(30, "red"), draw(30, "blue"));
    h.frames(2);
    assert!(h.shows("Source \u{21c4}") && h.shows("1 conflict"), "to settle: {:?}", h.texts);
    h.app.model.docs[doc].text = draw(30, "red");
    // As it was shown, after a restart.
    h.app.model.docs[doc].dirty = false;
    h.restart();
    assert!(h.wait_for(30.0, |h| h.shows("Source \u{21c4}")), "the source again: {:?}", h.texts);
}

/// An SVG bigger than two editors of different sizes, fitted to both: drawn
/// for the bigger one, once (each asked for its own again and again).
#[test]
fn an_svg_in_two_editors_is_drawn_once() {
    let mut h = Harness::new(json!({"sidebar": false}));
    let file = h.dir.join("big.svg");
    std::fs::write(&file, "<svg xmlns='http://www.w3.org/2000/svg' width='3000' height='3000'/>").unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 0);
    h.command("split_editor_down");
    h.command("split_editor_right");
    let state = |h: &Harness| h.app.win.editor.tabs.iter().find(|t| h.app.model.docs[t.doc].path == path).map(|t| (t.svg.pixels_wide(), t.svg.drawing())).unwrap();
    assert!(h.wait_for(30.0, |h| matches!(state(h), (Some(_), false))), "drawn");
    // (Drawn again for the bigger panel, if the smaller asked first.)
    std::thread::sleep(std::time::Duration::from_millis(100));
    h.frames(3);
    assert!(h.wait_for(30.0, |h| !state(h).1), "settled");
    let sizes: std::collections::HashSet<String> = h.texts.iter().filter(|(t, _)| t.starts_with("3000 ")).map(|(t, _)| t.clone()).collect();
    assert!(sizes.len() > 1, "panels of different sizes: {sizes:?}");
    let wide = state(&h).0;
    for _ in 0..10 {
        h.frames(1);
        assert_eq!(state(&h), (wide, false), "not drawn again");
        let asks: Vec<String> = h.app.model.ctx.repaint_causes().iter().filter(|c| c.file.ends_with("svg.rs")).map(|c| c.to_string()).collect();
        assert!(asks.is_empty(), "nor asks for frames: {asks:?}");
    }
}

/// A compressed SVG (svgz) is a picture with no source to turn to.
#[test]
fn an_svgz_is_a_picture() {
    let mut h = Harness::new(json!({"sidebar": false}));
    let file = h.dir.join("dot.svgz");
    // `<svg xmlns='http://www.w3.org/2000/svg' width='7' height='5'/>` in gzip.
    use base64::Engine;
    std::fs::write(&file, base64::engine::general_purpose::STANDARD.decode("H4sIAAAAAAACCrMpLktXqMjNySu2Vc8oKSmw0tcvLy/XKzfWyy9K1zcyMDDQB6pQVyjPTCnJsFU3V1fISM1MzyixVTdV17cDADphov0+AAAA").unwrap()).unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 0);
    assert!(h.wait_for(30.0, |h| h.app.win.editor.tabs.iter().any(|t| t.svg.pixels_wide() == Some(7))), "drawn: {:?}", h.texts);
    h.frames(2);
    assert!(!h.shows("Picture \u{21c4}") && !h.shows("Source \u{21c4}"), "no source: {:?}", h.texts);
}

/// Esc closes the composer, the scrollback search and the editor's find bar.
/// (egui takes the focus away on Esc before the frame; they waited for a
/// focus they no longer had, and stayed open.)
#[test]
fn escape_closes_composer_search_and_find() {
    let mut h = Harness::new(json!({}));
    let pane = h.app.active_pane_id().unwrap();
    h.command("composer");
    h.type_text("ls");
    assert_eq!(h.app.model.panes[&pane].composer.as_ref().map(|c| c.text.as_str()), Some("ls"), "typed into the composer");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.model.panes[&pane].composer.is_none(), "the composer closed");

    h.command("find");
    h.type_text("x");
    assert_eq!(h.app.model.panes[&pane].search.as_ref().map(|s| s.query.as_str()), Some("x"), "typed into the search");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.model.panes[&pane].search.is_none(), "the search closed");

    let file = h.dir.join("a.txt");
    std::fs::write(&file, "one two\n").unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.shows("Find") && h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)), "opened and read");
    h.frames(2);
    h.click_text("Find");
    h.type_text("two");
    assert_eq!(h.app.win.editor.find.as_ref().map(|f| f.query.as_str()), Some("two"), "typed into find");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.editor.find.is_none(), "the find bar closed");
}

/// A rendered table in read mode is selected like a spreadsheet: a drag
/// inside a cell copies those letters, a double click the cell, a drag
/// across cells the block (tab-separated), and its menu the whole table.
#[test]
fn table_cells_select_and_copy() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("t.md");
    std::fs::write(&file, "| name | size |\n|---|---|\n| weft.exe | 12 MB |\n| notes.md | 3 KB |\n\nend\n").unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.shows("Read") && h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)), "opened and read");
    h.frames(2);
    h.click_text("Read");
    let cell = |h: &Harness, t: &str| h.texts.iter().find(|(s, _)| s == t).map(|(_, r)| *r).unwrap_or_else(|| panic!("cell {t:?} is drawn"));
    // Some letters of one cell: from its left edge to its middle.
    let r = cell(&h, "weft.exe");
    h.drag(r.left_center(), r.center());
    h.frame(vec![Event::Copy]);
    let got = h.copied.take().expect("Ctrl+C copied");
    assert!(!got.is_empty() && got.len() < 8 && "weft.exe".starts_with(&got), "letters of the cell: {got:?}");
    // A block of cells.
    let (a, b) = (cell(&h, "weft.exe").center(), cell(&h, "3 KB").center());
    h.drag(a, b);
    h.frame(vec![Event::Copy]);
    assert_eq!(h.copied.take().as_deref(), Some("weft.exe\t12 MB\nnotes.md\t3 KB"));
    // The mark is drawn by the toolbar, above: from the next frame.
    h.frames(1);
    assert!(h.shows("\u{2713} copied"), "the copied mark");
    // With the keyboard elsewhere (the terminal, another field), Ctrl+C is
    // not the table's.
    h.ctx.memory_mut(|m| m.request_focus(egui::Id::new("some other field")));
    h.frame(vec![Event::Copy]);
    assert_eq!(h.copied.take(), None, "Ctrl+C elsewhere copies no cells");
    // One cell, by a double click.
    let c = cell(&h, "12 MB").center();
    h.double_click(c);
    h.frame(vec![Event::Copy]);
    assert_eq!(h.copied.take().as_deref(), Some("12 MB"));
    // A click lets go of it.
    let c = cell(&h, "size").center();
    h.click(c);
    h.frame(vec![Event::Copy]);
    assert_eq!(h.copied.take(), None, "nothing selected, nothing copied");
    // The menu: the whole table, tab-separated.
    let c = cell(&h, "name").center();
    h.right_click(c);
    h.click_text("Copy as TSV");
    assert_eq!(h.copied.take().as_deref(), Some("name\tsize\nweft.exe\t12 MB\nnotes.md\t3 KB"));
    // And as it is written in the file.
    let c = cell(&h, "name").center();
    h.right_click(c);
    h.click_text("Copy table (markdown)");
    assert_eq!(h.copied.take().as_deref(), Some("| name | size |\n|---|---|\n| weft.exe | 12 MB |\n| notes.md | 3 KB |"));
}

/// Files: new folder, rename and delete from a row's menu; Esc leaves a
/// dialog without doing anything.
#[test]
fn files_new_folder_rename_delete() {
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    let root = h.dir.join("tree");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("a.txt"), "hello").unwrap();
    let dir = root.display().to_string().replace('\\', "/");
    h.app.set_root("local", &dir);
    assert!(h.wait_for(20.0, |h| h.shows("a.txt") && h.shows("sub")), "the folder is listed");

    // Rename a.txt: the name is there to change; Enter does it.
    let row = h.at("a.txt");
    h.right_click(row);
    h.click_text("Rename\u{2026}");
    assert_eq!(h.app.win.file_op.as_ref().map(|o| o.name.as_str()), Some("a.txt"));
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("b.txt");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| root.join("b.txt").exists() && h.has("b.txt") && !h.has("a.txt")), "renamed, and listed again (its row, not the message)");
    assert!(!root.join("a.txt").exists());
    assert_eq!(std::fs::read_to_string(root.join("b.txt")).unwrap(), "hello");

    // A new folder inside sub.
    let row = h.at("sub");
    h.right_click(row);
    h.click_text("New folder\u{2026}");
    h.type_text("made");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| root.join("sub/made").is_dir() && h.has("made")), "made, and its row shown in the opened folder");

    // Delete, cancelled by Esc: nothing happens.
    let row = h.at("b.txt");
    h.right_click(row);
    h.click_text("Delete\u{2026}");
    assert!(h.shows("This cannot be undone."));
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(5);
    assert!(h.app.win.file_op.is_none() && root.join("b.txt").exists(), "Esc keeps the file");

    // Delete, for real.
    let row = h.at("b.txt");
    h.right_click(row);
    h.click_text("Delete\u{2026}");
    h.click_text("Delete for good");
    assert!(h.wait_for(20.0, |h| !root.join("b.txt").exists() && !h.has("b.txt")), "deleted, and its row gone from the list");
}

/// The palette matches fuzzily by default (letters in order), runs the best
/// match on Enter, and its mode button changes how the query is read and
/// is remembered.
#[test]
fn the_palette_is_fuzzy_and_its_mode_is_kept() {
    use crate::editfind::MatchMode;
    let mut h = Harness::new(json!({}));
    assert_eq!(h.app.model.settings.palette_mode, MatchMode::Fuzzy);
    h.command("palette");
    h.type_text("spldn");
    h.frames(2);
    assert!(h.shows("Split down"), "found by its letters");
    assert_eq!(h.app.win.pane_rects.len(), 1);
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(3);
    assert_eq!(h.app.win.pane_rects.len(), 2, "Enter ran the best match: the pane was split");
    // As typed: the same letters find nothing.
    h.command("palette");
    h.click_text("fuzzy");
    assert_eq!(h.app.model.settings.palette_mode, MatchMode::Text);
    assert!(h.app.win.palette.is_some(), "the palette stays open");
    h.type_text("spldn");
    h.frames(2);
    assert!(!h.shows("Split down"));
    h.key(Key::Escape, Modifiers::NONE);
    // Kept in settings.json.
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(h.dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved["palette_mode"], json!("Text"));
}

/// What was open comes back after a restart: the editor's files as they
/// were shown (source or rendered, read mode), the one in front, and the
/// folders opened in Files. Settings from before this was kept still load.
#[test]
fn a_restart_brings_back_what_was_open() {
    let mut h = Harness::new(json!({}));
    assert!(h.app.win.editor.tabs.is_empty() && !h.app.win.editor.visible, "old settings: nothing to restore");
    let (md, txt) = (h.dir.join("note.md"), h.dir.join("b.txt"));
    std::fs::write(&md, "# Title\n\ntext\n").unwrap();
    std::fs::write(&txt, "plain\n").unwrap();
    let p = |f: &std::path::Path| f.display().to_string().replace('\\', "/");
    h.app.open_file("local", &p(&md), 1);
    h.app.open_file("local", &p(&txt), 1);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)), "both loaded");
    h.app.win.editor.tabs[0].read = true;
    h.app.win.editor.tabs[0].rich = false;
    h.app.win.editor.active = 0;
    let dir = p(&h.dir);
    h.app.win.side.expanded.insert(("local".into(), format!("{dir}/sub")));

    h.restart();
    let files: Vec<(String, bool, bool)> = h.app.win.editor.tabs.iter().map(|t| (h.app.model.docs[t.doc].path.clone(), t.rich, t.read)).collect();
    assert_eq!(files, [(p(&md), false, true), (p(&txt), false, false)]);
    assert_eq!(h.app.win.editor.active, 0, "the one in front");
    assert!(h.app.win.editor.visible);
    assert!(h.app.win.side.expanded.contains(&("local".to_string(), format!("{dir}/sub"))));
    assert!(h.wait_for(20.0, |h| h.app.model.docs[h.app.win.editor.tabs[0].doc].text.starts_with("# Title") && h.app.model.docs[h.app.win.editor.tabs[1].doc].text == "plain\n"), "their text is read again");

    // A file that is gone meanwhile: its tab says so, the rest is there.
    std::fs::remove_file(&txt).unwrap();
    h.restart();
    assert_eq!(h.app.win.editor.tabs.len(), 2);
    assert!(h.wait_for(20.0, |h| h.app.model.docs[h.app.win.editor.tabs[1].doc].error.is_some() && h.app.model.docs[h.app.win.editor.tabs[0].doc].text.starts_with("# Title")), "the missing one explains itself");
}

fn dirty_file(h: &mut Harness, name: &str) -> (std::path::PathBuf, usize) {
    let file = h.dir.join(name);
    std::fs::write(&file, "old\n").unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.path == path && !f.loading)), "opened");
    let i = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
    h.app.model.docs[h.app.win.editor.tabs[i].doc].text = "new\n".into();
    h.app.model.docs[h.app.win.editor.tabs[i].doc].dirty = true;
    h.frames(2);
    (file, i)
}

/// Closing a file with unsaved changes asks: Cancel keeps it, "without
/// saving" drops the changes, "Save and close" writes them first. With the
/// setting off it closes at once, as before.
#[test]
fn closing_an_unsaved_file_asks() {
    use crate::app::CloseWhich;
    let mut h = Harness::new(json!({}));
    let (file, i) = dirty_file(&mut h, "a.txt");
    h.app.ask_close_files(i, CloseWhich::This);
    h.frames(2);
    assert!(h.shows("Unsaved changes") && h.shows("a.txt"), "asked, naming the file");
    assert_eq!(h.app.win.editor.tabs.len(), 1, "nothing closed yet");
    // Esc: as Cancel.
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.confirm.is_none() && h.app.win.editor.tabs.len() == 1 && h.app.model.docs[h.app.win.editor.tabs[0].doc].dirty);
    // Enter as it comes up is no answer (and goes nowhere else); once seen
    // a moment it is the first button: Save and close.
    h.app.ask_close_files(i, CloseWhich::This);
    h.frames(2);
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.app.win.confirm.is_some() && h.app.win.editor.tabs.len() == 1, "an Enter at once: no answer");
    h.app.win.confirm.as_mut().unwrap().quiet.since = Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.is_empty()), "Enter: saved and closed");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
    let (file, i) = dirty_file(&mut h, "a.txt");
    // Save and close.
    h.app.ask_close_files(i, CloseWhich::This);
    h.frames(2);
    h.click_text("Save and close");
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.is_empty()), "closed once saved");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
    // Without saving.
    let (file, i) = dirty_file(&mut h, "b.txt");
    h.app.ask_close_files(i, CloseWhich::This);
    h.frames(2);
    h.click_text("Close without saving");
    assert!(h.app.win.editor.tabs.is_empty());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old\n", "the changes were dropped");
    // A saved file never asks; nor does anything with the setting off.
    let (_, i) = dirty_file(&mut h, "c.txt");
    h.app.model.docs[h.app.win.editor.tabs[i].doc].dirty = false;
    h.app.ask_close_files(i, CloseWhich::This);
    assert!(h.app.win.confirm.is_none() && h.app.win.editor.tabs.is_empty());
    let (_, i) = dirty_file(&mut h, "d.txt");
    h.command("confirm_unsaved");
    assert!(!h.app.model.settings.confirm_unsaved);
    h.app.ask_close_files(i, CloseWhich::This);
    assert!(h.app.win.confirm.is_none() && h.app.win.editor.tabs.is_empty(), "off: closes at once");
}

/// Closing the window with unsaved changes is held back and asked about;
/// the answer closes it. With nothing to lose it closes at once.
#[test]
fn closing_weft_with_unsaved_files_asks() {
    let cancels = |h: &Harness| h.window.iter().any(|c| matches!(c, egui::ViewportCommand::CancelClose));
    let mut h = Harness::new(json!({}));
    h.close_window();
    assert!(!cancels(&h) && h.app.win.confirm.is_none(), "nothing to lose: it just closes");
    let (file, _) = dirty_file(&mut h, "a.txt");
    h.close_window();
    assert!(cancels(&h), "the close is held back");
    h.frames(2);
    assert!(h.shows("Close weft?") && h.shows("a.txt"));
    h.click_text("Cancel");
    assert!(h.app.win.confirm.is_none() && !h.app.model.quit_confirmed);
    // Asked again the next time; saving closes it.
    h.close_window();
    h.frames(2);
    // (The save can be done within the click's own frames.)
    h.window_log.clear();
    h.click_text("Save and close");
    assert!(h.wait_for(20.0, |h| h.app.model.quit_confirmed), "saved");
    h.frames(2);
    assert!(h.window_log.iter().any(|c| matches!(c, egui::ViewportCommand::Close)), "weft asks its window to close once saved");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
    h.close_window();
    assert!(!cancels(&h), "and the close goes through");
}

/// A file changed only in another window: that window losing its last
/// tab asks first (it keeps a terminal meanwhile, and after Cancel);
/// closing all of weft from the main window saves it with "Save and close".
#[test]
fn another_windows_unsaved_file_is_asked_about_and_saved() {
    let mut h = Harness::new(json!({}));
    h.app.open_window();
    h.frames(2);
    let no = h.app.others[0].win_no;
    let file = h.dir.join("a.txt");
    std::fs::write(&file, "old\n").unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.in_window(no, |a| a.open_file("local", &path, 1));
    assert!(h.wait_for(20.0, |h| h.app.others[0].editor.tabs.first().is_some_and(|t| !h.app.model.docs[t.doc].loading)), "opened there");
    let doc = h.app.others[0].editor.tabs[0].doc;
    (h.app.model.docs[doc].text, h.app.model.docs[doc].dirty) = ("new\n".into(), true);
    // Its last tab closed: asked, not dropped.
    let pane = h.app.others[0].tabs[0].active;
    h.app.in_window(no, |a| a.close_pane(pane));
    h.shown = Some(no);
    h.frames(2);
    assert_eq!(h.app.others.len(), 1, "not closed over a.txt");
    assert!(h.shows("Close this window?") && h.shows("a.txt"), "asked about it there");
    assert_eq!(h.app.others[0].tabs.len(), 1, "a terminal kept meanwhile");
    h.click_text("Cancel");
    h.frames(2);
    h.shown = None;
    assert!(h.app.others.len() == 1 && h.app.model.docs[doc].dirty, "Cancel: kept, unsaved");
    // weft closed from the main window: asked there, saved by its tab in
    // the other window.
    h.close_window();
    h.frames(2);
    assert!(h.shows("Close weft?") && h.shows("a.txt"));
    h.click_text("Save and close");
    assert!(h.wait_for(20.0, |h| h.app.model.quit_confirmed), "saved, then closed");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
}

/// A memo typed in another window just before it closes is written (memos
/// save themselves a moment after typing; the window's close comes first).
#[test]
fn a_memo_in_a_closing_window_is_written() {
    let mut h = Harness::new(json!({}));
    h.app.open_window();
    h.frames(2);
    let no = h.app.others[0].win_no;
    h.app.in_window(no, |a| a.new_memo());
    h.frames(2);
    let doc = h.app.others[0].editor.tabs.last().expect("a memo there").doc;
    let path = h.app.model.docs[doc].path.clone();
    (h.app.model.docs[doc].text, h.app.model.docs[doc].dirty) = ("last words".into(), true);
    h.shown = Some(no);
    h.close_window();
    h.frames(1);
    h.shown = None;
    h.frames(1);
    assert!(h.app.others.is_empty(), "closed");
    assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some("last words"));
}

/// A tab dragged well above or below the tab bar comes off it (as in
/// Chrome, Windows Terminal): it follows the pointer and says what letting
/// go does; back near the bar it is on it again; let go of off the bar,
/// even over the terminal, it opens a new window there. A window's only
/// tab says it stays, and does.
#[test]
fn a_tab_dragged_off_the_bar_makes_a_window() {
    use egui::{vec2, Event, PointerButton};
    let mut h = Harness::new(json!({}));
    let first = h.app.win.tabs[0].active;
    let tab = |h: &Harness, i: usize| h.app.win.strip_at.as_ref().expect("the strip on the screen").1[i].center() - crate::testkit::SCREEN_AT.to_vec2();
    let only = tab(&h, 0);
    let mv = |h: &mut Harness, p: egui::Pos2| h.frame(vec![Event::PointerMoved(p)]);
    // The only tab: it would stay.
    mv(&mut h, only);
    h.frame(vec![h.button(only, PointerButton::Primary, true)]);
    for k in 1..=6 {
        mv(&mut h, only + vec2(0.0, 30.0 * k as f32));
    }
    assert!(h.app.win.tabbar.torn && h.shows("Stays: the window's only tab"), "off the bar, said to stay");
    h.frame(vec![h.button(only + vec2(0.0, 180.0), PointerButton::Primary, false)]);
    h.frames(2);
    assert!(h.app.others.is_empty() && h.app.win.tabs.len() == 1 && !h.app.win.tabbar.torn, "stayed");
    // Two tabs: the second dragged down, back up, down again, let go of
    // over the terminal.
    h.app.new_tab("local", None);
    h.frames(3);
    let second = h.app.win.tabs[1].active;
    let from = tab(&h, 1);
    mv(&mut h, from);
    h.frame(vec![h.button(from, PointerButton::Primary, true)]);
    for k in 1..=4 {
        mv(&mut h, from + vec2(5.0 * k as f32, 8.0 * k as f32));
    }
    assert!(!h.app.win.tabbar.torn, "a little below the bar: still on it");
    for k in 1..=6 {
        mv(&mut h, from + vec2(20.0, 32.0 + 30.0 * k as f32));
    }
    h.frames(1);
    assert!(h.app.win.tabbar.torn && h.shows("New window"), "off the bar, a new window said");
    assert!(h.app.model.tab_drag.is_some_and(|d| d.0 == 0), "the other windows told");
    mv(&mut h, from + vec2(0.0, 4.0));
    mv(&mut h, from + vec2(0.0, 2.0));
    assert!(!h.app.win.tabbar.torn && !h.shows("New window") && h.app.model.tab_drag.is_none(), "back on the bar");
    let off = from + vec2(40.0, 250.0);
    for k in 1..=6 {
        mv(&mut h, from + (off - from) * k as f32 / 6.0);
    }
    h.frame(vec![h.button(off, PointerButton::Primary, false)]);
    h.frames(2);
    assert_eq!(h.app.win.tabs.iter().map(|t| t.active).collect::<Vec<_>>(), vec![first], "gone from here");
    assert_eq!(h.app.others.len(), 1, "a new window");
    assert_eq!(h.app.others[0].tabs[0].active, second, "with that tab");
    assert!(h.app.model.tab_drag.is_none());
}

/// A restart closes all of weft, whichever window it is chosen in: from
/// another window it asks about the main window's unsaved file too (closing
/// that window alone does not), in the window it was chosen in.
#[test]
fn a_restart_from_another_window_asks_about_every_window() {
    let mut h = Harness::new(json!({}));
    let _ = dirty_file(&mut h, "a.txt");
    h.app.open_window();
    h.frames(2);
    let no = h.app.others[0].win_no;
    assert_eq!(h.app.in_window(no, |a| a.may_quit(false)), Some(true), "closing that window alone loses nothing");
    assert_eq!(h.app.in_window(no, |a| a.may_quit(true)), Some(false), "a restart is held back");
    assert!(h.app.win.confirm.is_none() && h.app.others[0].confirm.is_some(), "asked in the window it was chosen in");
    h.shown = Some(no);
    h.frames(2);
    assert!(h.shows("Restart weft?") && h.shows("a.txt"), "about the main window's file");
    h.click_text("Cancel");
    h.frames(2);
    h.shown = None;
    assert!(h.app.others[0].confirm.is_none() && !h.app.model.quit_confirmed && h.app.others.len() == 1, "Cancel closes nothing");
}

/// Closing a terminal where a command is still running asks; an idle one
/// closes at once.
#[test]
fn closing_a_busy_terminal_asks() {
    let mut h = Harness::new(json!({}));
    h.command("split_right");
    assert_eq!(h.app.model.panes.len(), 2);
    let id = h.app.active_pane_id().unwrap();
    assert_eq!(h.app.running_in(id), None, "nothing known to run");
    // The shell says a command started (OSC 133 C after a prompt and input).
    let osc = "\x1b]133;A\x07$ \x1b]133;B\x07make -j8\r\n\x1b]133;C\x07building\r\n";
    {
        let p = h.app.model.panes.get_mut(&id).unwrap();
        for b in osc.bytes() {
            p.parser.advance(&mut p.term, &[b]);
        }
    }
    assert!(h.app.running_in(id).is_some(), "a command is running");
    h.command("close_pane");
    assert_eq!(h.app.model.panes.len(), 2, "not closed yet");
    assert!(h.shows("Still running"));
    h.click_text("Cancel");
    assert_eq!(h.app.model.panes.len(), 2);
    h.command("close_pane");
    h.click_text("Close anyway");
    assert_eq!(h.app.model.panes.len(), 1, "closed on the answer");
    // The other one is idle: no question.
    h.command("split_right");
    h.command("close_pane");
    assert!(h.app.win.confirm.is_none());
    assert_eq!(h.app.model.panes.len(), 1);
}

/// weft says which version it is: in Help, and from the palette's About.
#[test]
fn the_version_is_shown() {
    let mut h = Harness::new(json!({}));
    let line = crate::version::line();
    assert!(line.contains(env!("CARGO_PKG_VERSION")));
    h.command("help");
    h.frames(2);
    assert!(h.shows(&line), "Help shows {line:?}");
    h.app.win.help = None;
    h.command("about");
    assert!(h.shows(&line), "About says it");
    // And on Windows which console host the terminals run on: Windows'
    // own, with nothing set and none beside the test binary.
    if cfg!(windows) {
        assert_eq!(h.app.model.console_host.what, "Windows' own (conhost.exe)");
        assert!(h.shows("console host: Windows' own"), "About names the console host");
        h.command("display_test");
        h.frames(2);
        assert!(h.shows("console host: Windows' own"), "and so does Display test");
    }
}

/// "Save and close", and while the save is on its way another file is
/// changed: weft asks about that one instead of closing over it. Cancel
/// then closes nothing, also not later.
#[test]
fn saving_then_closing_asks_about_what_changed_meanwhile() {
    use crate::confirm::{AfterSave, Ask};
    let mut h = Harness::new(json!({}));
    let (a, _) = dirty_file(&mut h, "a.txt");
    let (b, _) = dirty_file(&mut h, "b.txt");
    let key = |f: &std::path::Path| ("local".to_string(), f.display().to_string().replace('\\', "/"));
    // As after "Save and close" with only a.txt unsaved: a.txt is saved by
    // now, b.txt was changed since.
    h.app.model.docs[h.app.win.editor.tabs[0].doc].dirty = false;
    h.app.win.after_save = Some(AfterSave { ask: Ask::Quit { restart: false }, files: vec![key(&a)], asked: true });
    h.window_log.clear();
    h.frames(3);
    assert!(!h.window_log.iter().any(|c| matches!(c, egui::ViewportCommand::Close)), "not closed over b.txt");
    assert!(h.shows("Close weft?") && h.shows("b.txt"), "asked about b.txt");
    assert!(!h.app.model.quit_confirmed);
    h.click_text("Cancel");
    h.frames(5);
    assert!(h.app.win.after_save.is_none() && h.app.win.confirm.is_none() && !h.app.model.quit_confirmed, "Cancel: nothing waits to close");
    assert!(!h.window_log.iter().any(|c| matches!(c, egui::ViewportCommand::Close)));
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "old\n");
    assert_eq!(h.app.win.editor.tabs.len(), 2);
}

/// Esc closes whatever is open on top: every dialog, menu and picker.
#[test]
fn every_dialog_closes_on_escape() {
    use crate::app::App;
    type IsOpen = fn(&App) -> bool;
    let dialogs: [(&str, IsOpen); 10] = [
        ("help", |a| a.win.help.is_some()),
        ("keys", |a| a.win.keys_window.is_some()),
        ("privacy", |a| a.model.records_window.is_some()),
        ("serial", |a| a.win.serial_dialog.is_some()),
        ("palette", |a| a.win.palette.is_some()),
        ("connect", |a| a.win.connect.is_some()),
        ("open_memo", |a| a.win.memo_picker),
        ("fonts", |a| a.win.font_menu.is_some()),
        ("theme", |a| a.win.theme_menu.is_some()),
        ("display_test", |a| a.win.display_test.is_some()),
    ];
    let mut stayed = Vec::new();
    for (cmd, open) in dialogs {
        let mut h = Harness::new(json!({}));
        h.command(cmd);
        h.frames(2);
        assert!(open(&h.app), "{cmd} opens");
        h.key(Key::Escape, Modifiers::NONE);
        h.frames(2);
        if open(&h.app) {
            stayed.push(cmd);
        }
    }
    assert!(stayed.is_empty(), "Esc left these open: {stayed:?}");
}

fn files_on(h: &mut Harness, names: &[&str]) -> (std::path::PathBuf, String) {
    let root = h.dir.join("tree");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    for n in names {
        std::fs::write(root.join(n), format!("{n} text")).unwrap();
    }
    let dir = root.display().to_string().replace('\\', "/");
    h.app.set_root("local", &dir);
    assert!(h.wait_for(20.0, |h| h.has("sub")), "the folder is listed");
    (root, dir)
}

/// A file dragged onto a folder row is copied into it, and stays where it was.
#[test]
fn dragging_a_file_onto_a_folder_copies_it() {
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    let (root, _) = files_on(&mut h, &["a.txt"]);
    let (from, to) = (h.at_exact("a.txt"), h.at_exact("sub"));
    h.drag(from, to);
    assert!(h.wait_for(20.0, |_| root.join("sub/a.txt").is_file()), "copied into the folder");
    assert_eq!(std::fs::read_to_string(root.join("sub/a.txt")).unwrap(), "a.txt text");
    assert!(root.join("a.txt").is_file(), "the original stays");
    assert!(h.app.win.file_drag.is_none());
}

/// The eye menu in Files shows and hides hidden files, and is kept.
#[test]
fn files_show_hidden_from_the_eye_menu() {
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    files_on(&mut h, &[".secret", "seen.txt"]);
    assert!(h.has("seen.txt") && !h.has(".secret"), "hidden files are not listed at first");
    h.click_text("\u{f06e}");
    h.click_text("Hidden files");
    assert!(h.app.model.settings.show_hidden);
    assert!(h.wait_for(20.0, |h| h.has(".secret")), "now listed");
    h.click_text("Hidden files");
    assert!(h.wait_for(20.0, |h| !h.has(".secret") && h.has("seen.txt")), "and hidden again");
}

/// Typing in Files finds names under the folder: hidden ones only while
/// hidden files are shown (the names found with them on were still found
/// after they were turned off), git-ignored ones only while those are
/// (they were always found).
#[test]
fn files_search_follows_hidden_files() {
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    let (root, _) = files_on(&mut h, &["seen.txt"]);
    std::fs::create_dir_all(root.join(".claude").join("worktrees")).unwrap();
    std::fs::write(root.join("sub").join("worktree-notes.txt"), "x").unwrap();
    h.command("hidden_files");
    assert!(h.app.model.settings.show_hidden);
    h.app.win.side.filter = "worktr".into();
    assert!(h.wait_for(20.0, |h| h.shows("worktrees") && h.shows("worktree-notes.txt")), "with hidden files: both found");
    h.command("hidden_files");
    assert!(!h.app.model.settings.show_hidden);
    assert!(h.wait_for(20.0, |h| !h.shows("worktrees") && h.shows("worktree-notes.txt")), "without: the hidden folder is not found");
    // What git ignores: found only while git-ignored files are shown.
    if !std::process::Command::new("git").arg("-C").arg(&root).args(["init", "-q"]).output().is_ok_and(|o| o.status.success()) {
        return; // no git here
    }
    std::fs::write(root.join(".gitignore"), "worktree-build/\n").unwrap();
    std::fs::create_dir_all(root.join("worktree-build")).unwrap();
    h.app.model.settings.show_ignored = true;
    h.app.model.files.names.clear();
    assert!(h.wait_for(20.0, |h| h.shows("worktree-build")), "git-ignored shown: found");
    h.app.model.settings.show_ignored = false;
    assert!(h.wait_for(20.0, |h| !h.shows("worktree-build") && h.shows("worktree-notes.txt")), "not shown: not found");
}

/// A path typed (or pasted) in the Files filter is matched with each
/// file's full path, narrowing as it is typed, as VS Code's Quick Open
/// (only the part under the folder was matched: a full path found
/// nothing); `~`, `./`, `../` made full; one outside the folder shown
/// (in none of its names) gone to or opened when it is there. And a text
/// field's right click has Paste (it had no menu), the clipboard's text
/// put in.
#[test]
fn a_path_typed_in_files_is_gone_to() {
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    let (root, _) = files_on(&mut h, &["seen.txt"]);
    let sub = root.join("sub");
    std::fs::write(sub.join("inner.txt"), "x").unwrap();
    let field = h.at(h.app.model.settings.find_mode.hint());
    h.right_click(field);
    assert!(h.shows("Paste") && h.shows("Select all"), "a text field's menu");
    h.window_log.clear();
    h.click_text("Paste");
    assert!(h.window_log.contains(&egui::ViewportCommand::RequestPaste), "the clipboard asked of the window");
    // (The window gives the field what is on the clipboard.)
    let typed = format!("{}/", root.display());
    h.frame(vec![egui::Event::Paste(typed.clone())]);
    h.frames(1);
    assert_eq!(h.app.win.side.filter, typed, "pasted in the field");
    use crate::editfind::MatchMode;
    for mode in [MatchMode::Fuzzy, MatchMode::Text] {
        h.app.model.settings.find_mode = mode;
        h.app.win.side.filter = typed.clone();
        assert!(h.wait_for(20.0, |h| h.shows("inner.txt") && h.shows("seen.txt")), "{mode:?}: everything under the folder typed");
        // Typed on, a letter at a time: fewer.
        h.app.win.side.filter = format!("{typed}su");
        assert!(h.wait_for(20.0, |h| h.shows("inner.txt") && !h.shows("seen.txt")), "{mode:?}: narrowed as it is typed");
        h.app.win.side.filter = "./sub/".into();
        assert!(h.wait_for(20.0, |h| h.shows("inner.txt") && !h.shows("seen.txt")), "{mode:?}: ./ from the folder shown");
    }
    // Outside the folder shown: gone to, opened; not there, nothing said.
    let norm = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let sub_s = sub.display().to_string();
    h.app.set_root("local", &sub_s.replace('\\', "/"));
    h.app.win.side.filter = "../".into();
    assert!(h.wait_for(20.0, |h| h.shows("outside this folder \u{00b7} click or Enter: show it")), "..: the folder above");
    h.click_text("show it");
    assert_eq!(h.app.win.side.root.as_ref().map(|r| norm(&r.1)), Some(norm(&root.display().to_string())), "shown in Files, no .. in it");
    assert!(h.app.win.side.filter.is_empty() && !h.app.win.side.follow, "the filter emptied; the terminal's folder no longer followed");
    h.app.set_root("local", &sub_s.replace('\\', "/"));
    h.app.win.side.filter = format!("{}", root.join("nope").display());
    h.frames(5);
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.frames(5);
    assert!(!h.shows("outside this folder"), "not there: nothing said (it is being typed)");
    h.app.win.side.filter = format!("{}", root.join("seen.txt").display());
    assert!(h.wait_for(20.0, |h| h.shows("click or Enter: open it")), "a file outside");
    h.click_text("open it");
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().any(|t| h.app.model.docs[t.doc].path.ends_with("seen.txt"))), "opened");
    h.app.win.side.filter = "~".into();
    assert!(h.wait_for(20.0, |h| h.shows("click or Enter: show it")), "~: the home folder");
    // In the folder, deeper than its names go (they are its first 20000,
    // a home folder has more): the path typed is asked of the host too.
    let r = root.display().to_string().replace('\\', "/");
    h.app.set_root("local", &r);
    let shown = (h.app.model.settings.show_hidden, h.app.model.settings.show_ignored);
    let none = crate::app::FindIndex { entries: Vec::new(), full: Vec::new(), truncated: true, unread: Vec::new(), unread_n: 0, at: std::time::Instant::now(), generation: 99, shown };
    h.app.model.files.names.insert(("local".into(), r.clone()), none);
    h.app.win.side.filter = "sub/nope.txt".into();
    h.frames(5);
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.frames(5);
    assert!(!h.shows("this path"), "not there: nothing said");
    h.app.win.side.filter = "sub/inner.txt".into();
    assert!(h.wait_for(20.0, |h| h.shows("this path \u{00b7} click or Enter: open it")), "there, though not among the names");
    assert!(h.app.model.files.names[&("local".to_string(), r.clone())].entries.is_empty(), "(not found among them)");
    h.click_text("open it");
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().any(|t| h.app.model.docs[t.doc].path.ends_with("inner.txt"))), "opened");
    // Typed on, as in a shell: its folder read, what in it starts so.
    let fresh = |h: &mut Harness| {
        let none = crate::app::FindIndex { entries: Vec::new(), full: Vec::new(), truncated: true, unread: Vec::new(), unread_n: 0, at: std::time::Instant::now(), generation: 99, shown };
        h.app.model.files.names.insert(("local".into(), r.clone()), none);
    };
    fresh(&mut h);
    h.app.win.side.filter = "sub/in".into();
    assert!(h.wait_for(20.0, |h| h.shows("inner.txt") && h.shows("in ")), "the folder typed, read: what starts so");
    fresh(&mut h);
    h.app.win.side.filter = "./s".into();
    assert!(h.wait_for(20.0, |h| h.shows("sub/") && h.shows("seen.txt") && h.app.model.pending.is_empty()), "./s: both");
    h.frames(2);
    h.click_text("sub/");
    assert_eq!(h.app.win.side.filter, "./sub/", "a folder: gone on into in the filter");
    // (Its tab closed first: the name is then the list's row only, waited
    // for with the folder read to its end. It was the tab's that was seen,
    // and the row clicked while the list under it was still being read:
    // now and then, with the machine busy, nothing opened.)
    h.app.win.editor.tabs.clear();
    h.frames(2);
    assert!(h.wait_for(20.0, |h| h.shows("inner.txt") && h.app.model.pending.is_empty()), "what is in it");
    h.frames(2);
    h.click_text("inner.txt");
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().any(|t| h.app.model.docs[t.doc].path.ends_with("inner.txt"))), "a file: opened; shown: {:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    assert!(h.app.win.side.filter.is_empty());
    // Another, with that one open: the editor goes to it (it got a tab,
    // and the editor stayed on the file it showed).
    fresh(&mut h);
    h.app.win.side.filter = "./se".into();
    assert!(h.wait_for(20.0, |h| h.shows("seen.txt") && h.app.model.pending.is_empty()), "./se: the file beside");
    h.frames(2);
    h.click_text("seen.txt");
    let front = |h: &Harness| h.app.editor_file_of(h.app.win.editor_focus).map(|(_, p)| p);
    assert!(h.wait_for(20.0, |h| front(h).is_some_and(|p| p.ends_with("seen.txt"))), "the editor shows the file opened: {:?}", front(&h));
    h.frames(3);
    assert!(front(&h).is_some_and(|p| p.ends_with("seen.txt")), "and stays on it: {:?}", front(&h));
    assert!(h.app.win.side.filter.is_empty());
    // A folder named with ( ) + (no pattern in text or fuzzy): its files
    // listed too (none were).
    std::fs::create_dir_all(root.join("p (x)+")).unwrap();
    std::fs::write(root.join("p (x)+").join("deep.txt"), "x").unwrap();
    for (mode, q) in [(MatchMode::Fuzzy, "p (x)+/d"), (MatchMode::Text, "p (x)+/d"), (MatchMode::Glob, "p (x)+/d"), (MatchMode::Regex, "p \\(x\\)\\+/d")] {
        h.app.model.settings.find_mode = mode;
        fresh(&mut h);
        h.app.win.side.filter = q.into();
        assert!(h.wait_for(20.0, |h| h.shows("deep.txt")), "{mode:?}: in p (x)+ as {q}");
    }
    // Gone on into from there: the folder's name escaped as typed.
    std::fs::create_dir_all(root.join("p (x)+").join("q (y)")).unwrap();
    std::fs::write(root.join("p (x)+").join("q (y)").join("z.txt"), "x").unwrap();
    fresh(&mut h);
    h.app.win.side.filter = "p \\(x\\)\\+/q".into();
    // (Read to its end, as above: the row moves until then.)
    assert!(h.wait_for(20.0, |h| h.shows("q (y)/") && h.app.model.pending.is_empty()), "the folder listed");
    h.frames(2);
    h.click_text("q (y)/");
    assert_eq!(h.app.win.side.filter, "p \\(x\\)\\+/q \\(y\\)/");
    assert!(h.wait_for(20.0, |h| h.shows("z.txt")), "what is in it");
    // A full path pasted in regex mode: the names under it found as it is
    // (its ( ) were a group: none). (The names indexed again: made since.)
    fresh(&mut h);
    h.app.model.files.names.clear();
    h.app.win.side.filter = format!("{}/p (x)+/", root.display());
    let listed = |h: &Harness, mode| h.app.win.find_result.as_ref().is_some_and(|r| r.error.is_none() && r.total > 0 && r.mode == mode);
    // (Windows' \ in it: the path as it is, the regex none or finding none.
    // With / only it is a regex: its ( ) a group, as regex mode has them;
    // escaped below.)
    if cfg!(windows) {
        assert!(h.wait_for(20.0, |h| listed(h, MatchMode::Text)), "names under the full path: {:?}", h.app.win.find_result.as_ref().map(|r| (&r.key, r.total, &r.error)));
        h.frames(2);
        assert!(h.shows("found as the path it is"), "said so");
    } else {
        assert!(h.wait_for(20.0, |h| h.app.win.find_result.as_ref().is_some_and(|r| r.mode == MatchMode::Regex && r.total == 0)), "a regex as typed");
    }
    // And a regex of full paths, as typed.
    let slashed = root.display().to_string().replace('\\', "/");
    h.app.win.side.filter = format!("{}/p .x.\\+/.*\\.txt$", regex::escape(&slashed));
    assert!(h.wait_for(20.0, |h| listed(h, MatchMode::Regex) && h.shows("deep.txt")), "a regex of full paths: {:?}", h.app.win.find_result.as_ref().map(|r| (&r.key, r.total, &r.error)));
    // Names matched as names (a glob's * not past a /, its end the name's).
    std::fs::write(root.join("p (x)+").join("deep.txt.bak"), "x").unwrap();
    h.app.model.files.names.clear();
    h.app.model.settings.find_mode = MatchMode::Glob;
    h.app.win.side.filter = "*.txt".into();
    assert!(h.wait_for(20.0, |h| h.app.win.find_result.as_ref().is_some_and(|r| r.total > 0) && h.shows("deep.txt")), "a glob among the names");
    assert!(!h.shows("deep.txt.bak"), "*.txt: not .txt.bak");
    h.app.model.settings.find_mode = MatchMode::Fuzzy;
    h.app.win.side.filter.clear();
    // A pattern is no path: matched among the names as ever.
    h.app.win.side.filter = "sub/*.txt".into();
    h.frames(5);
    assert!(h.app.win.side.goto.is_none(), "not asked of the host");
    // Outside the folder shown, the mode's pattern after the folders typed
    // (they nothing: `../run/qid-(141|ab)-` found none): read with the
    // mode's rules first (`\.\.` is `..` in regex), then as a path, the
    // pattern matched in the folder it names.
    let run = root.join("run");
    std::fs::create_dir_all(run.join("qid-ab-b")).unwrap();
    std::fs::write(run.join("qid-ab-b").join("in.txt"), "x").unwrap();
    std::fs::write(run.join("qid-141-a.txt"), "x").unwrap();
    std::fs::write(run.join("qid-999-c.txt"), "x").unwrap();
    h.app.set_root("local", &sub_s.replace('\\', "/"));
    let only = |h: &Harness, yes: &[&str], no: &[&str]| yes.iter().all(|n| h.shows(n)) && !no.iter().any(|n| h.shows(n));
    h.app.model.settings.find_mode = MatchMode::Regex;
    for q in ["../run/qid-(141|ab)-", "\\.\\./run/qid-(141|ab)-"] {
        h.app.win.side.filter = q.into();
        assert!(h.wait_for(20.0, |h| only(h, &["qid-141-a.txt", "qid-ab-b/"], &["qid-999-c.txt"])), "regex {q}: the two");
    }
    h.app.win.side.filter = "../run/qid-.*-c".into();
    assert!(h.wait_for(20.0, |h| only(h, &["qid-999-c.txt"], &["qid-141-a.txt"])), "regex: from a name's start");
    // (The folder listed by now: what is not shown is not there.)
    h.app.win.side.filter = "../run/id-(1)".into();
    h.frames(3);
    assert!(!h.shows("qid-141-a.txt"), "regex: a name's start, not inside it");
    h.app.win.side.filter = "../run/qid-(ab".into();
    assert!(h.wait_for(5.0, |h| h.shows("unclosed group")), "a regex still being typed: why it finds none");
    assert!(!h.shows("qid-ab-b/"));
    h.app.model.settings.find_mode = MatchMode::Glob;
    h.app.win.side.filter = "../run/qid-[19]*".into();
    assert!(h.wait_for(20.0, |h| only(h, &["qid-141-a.txt", "qid-999-c.txt"], &["qid-ab-b/"])), "glob: the whole name");
    h.app.model.settings.find_mode = MatchMode::Fuzzy;
    h.app.win.side.filter = "../run/q9c".into();
    assert!(h.wait_for(20.0, |h| only(h, &["qid-999-c.txt"], &["qid-141-a.txt"])), "fuzzy: the letters in order");
    h.app.model.settings.find_mode = MatchMode::Text;
    h.app.win.side.filter = "../run/qid-1".into();
    assert!(h.wait_for(20.0, |h| only(h, &["qid-141-a.txt"], &["qid-999-c.txt"])), "text: what starts so");
    h.app.win.side.filter = "../run/id-1".into();
    h.frames(3);
    assert!(!h.shows("qid-141-a.txt"), "text: what starts so, not what has it");
    // A folder found by a pattern: gone on into, its name as the mode reads it.
    h.app.model.settings.find_mode = MatchMode::Regex;
    h.app.win.side.filter = "../run/qid-(ab)".into();
    assert!(h.wait_for(20.0, |h| h.shows("qid-ab-b/")));
    h.click_text("qid-ab-b/");
    assert_eq!(h.app.win.side.filter, "../run/qid-ab-b/");
    assert!(h.wait_for(20.0, |h| h.shows("in.txt")), "what is in it");
    std::fs::create_dir_all(run.join("a.b(1)")).unwrap();
    std::fs::write(run.join("a.b(1)").join("k.txt"), "x").unwrap();
    h.app.win.side.filter = "../run/a\\.b".into();
    assert!(h.wait_for(20.0, |h| h.shows("a.b(1)/")));
    h.click_text("a.b(1)/");
    assert_eq!(h.app.win.side.filter, "../run/a.b\\(1\\)/", "its ( ) escaped, its dot a folder's");
    assert!(h.wait_for(20.0, |h| h.shows("k.txt")), "what is in it");
    // A Windows path's \ before a dot, a * (no name has one): a folder's end.
    if cfg!(windows) {
        std::fs::create_dir_all(run.join(".dot")).unwrap();
        std::fs::write(run.join(".dot").join("in-dot.txt"), "x").unwrap();
        let win = run.display().to_string().replace('/', "\\");
        h.app.win.side.filter = format!("{win}\\.dot\\");
        assert!(h.wait_for(20.0, |h| h.shows("in-dot.txt")), "regex: {win}\\.dot\\");
        h.app.model.settings.find_mode = MatchMode::Glob;
        h.app.win.side.filter = format!("{win}\\*-c.txt");
        assert!(h.wait_for(20.0, |h| only(h, &["qid-999-c.txt"], &["qid-141-a.txt"])), "glob: {win}\\*-c.txt");
        // A path pasted, its ( ) a regex's group: still gone to as it is.
        h.app.model.settings.find_mode = MatchMode::Regex;
        std::fs::create_dir_all(run.join("p (x)")).unwrap();
        h.app.win.side.filter = format!("{win}\\p (x)\\");
        assert!(h.wait_for(20.0, |h| h.shows("outside this folder \u{00b7} click or Enter: show it")), "the row to go there");
    }
    // Past one folder outside it: only its last name can be a pattern, said.
    h.app.model.settings.find_mode = MatchMode::Glob;
    h.app.win.side.filter = "../run/*/in.txt".into();
    assert!(h.wait_for(20.0, |h| h.shows("a pattern only in the last name")), "said");
}

/// A new memo takes typing at once, and its Save button writes it.
#[test]
fn a_memo_is_typed_and_saved() {
    let mut h = Harness::new(json!({}));
    h.command("new_memo");
    h.frames(3);
    let path = h.app.model.docs[h.app.win.editor.tabs.last().expect("a memo is open").doc].path.clone();
    h.type_text("remember this");
    h.frames(2);
    assert_eq!(h.app.model.docs[h.app.win.editor.tabs.last().unwrap().doc].text, "remember this", "typed into the memo");
    h.click_text("Save");
    assert!(h.wait_for(20.0, |_| std::fs::read_to_string(&path).is_ok_and(|t| t == "remember this")), "on disk");
}

/// Copy mode and a terminal scrolled back are said in the status bar, not
/// drawn over the terminal's text (a program's own words were covered).
#[test]
fn copy_mode_and_scrollback_are_said_in_the_status_bar() {
    let mut h = Harness::new(json!({}));
    let id = h.app.active_pane_id().unwrap();
    // The pane's program says what it says first (ConPTY clears the screen
    // as it starts): then the lines, so they stay to be scrolled back over.
    let mut quiet = 0;
    let mut seen = h.app.model.panes[&id].term.generation;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while quiet < 5 && std::time::Instant::now() < until {
        h.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let now = h.app.model.panes[&id].term.generation;
        quiet = if now == seen { quiet + 1 } else { 0 };
        seen = now;
    }
    {
        let p = h.app.model.panes.get_mut(&id).unwrap();
        let mut parser = vte::Parser::new();
        let lines: String = (0..200).map(|i| format!("line {i}\r\n")).collect();
        p.term.feed(&mut parser, lines.as_bytes());
    }
    h.frames(2);
    h.command("copy_mode");
    h.frames(2);
    assert!(h.texts.iter().any(|t| t.0.trim().starts_with("COPY ·")), "copy mode said");
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(!h.texts.iter().any(|t| t.0.trim().starts_with("COPY ·")), "and no more");
    h.app.model.panes.get_mut(&id).unwrap().scroll = 5;
    h.frames(2);
    assert!(h.texts.iter().any(|t| t.0.trim() == "5 lines below — scroll or type to return"), "scrolled back said");
}

/// A running command whose badge has no room (a program filled its row
/// with Korean, two columns each): no badge over the text, its time in the
/// status bar instead.
#[test]
fn a_running_commands_time_shows_when_its_badge_cannot() {
    let script = std::env::temp_dir().join(format!("weft-fullrow-{}.py", std::process::id()));
    // The top ten rows, each in place (no scrolling): the prompt's row is
    // among them wherever the shell put it (zsh may print a blank line first).
    std::fs::write(&script, "import sys,time\nE=chr(27)\nfor r in range(1, 11):\n    sys.stdout.write(E+'['+str(r)+';1H'+E+'[2K'+'\u{d55c}\u{ae00} '*33)\nsys.stdout.write(E+'[12;1H')\nsys.stdout.flush()\ntime.sleep(30)\n").unwrap();
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "session": [{"t": "Pane", "host": "local", "cwd": null}], "sidebar": false}));
    let id = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(90.0, |h| h.app.model.panes[&id].term.integrated && h.app.model.panes[&id].term.at_prompt()), "at the prompt");
    h.frames(5);
    h.type_text(&format!("{} -u \"{}\"", crate::testkit::py(), script.display().to_string().replace('\\', "/")));
    // (Typed in full before Enter: a busy machine's shell takes a moment.)
    assert!(h.wait_for(20.0, |h| h.texts.iter().any(|t| t.0.contains("weft-fullrow"))), "typed");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(30.0, |h| h.app.model.panes[&id].running_hidden.is_some()), "the badge had no room");
    assert!(h.wait_for(5.0, |h| h.texts.iter().any(|t| t.0.trim().starts_with("\u{25cf} running"))), "its time in the status bar");
    h.key(Key::C, Modifiers::CTRL);
    let _ = std::fs::remove_file(&script);
}

/// The editor's buttons stay where they are while the word beside Save
/// changes (editing…, ✓ saved, saved automatically; unsaved, saving…) and
/// while Copy says ✓ copied.
#[test]
fn the_editor_buttons_stay_put() {
    let mut h = Harness::new(json!({}));
    h.command("new_memo");
    h.frames(3);
    let at = |h: &Harness, t: &str| h.at_exact(t).x;
    let saved_auto = (at(&h, "Delete…"), at(&h, "Read"));
    h.type_text("x");
    h.frames(2);
    assert!(h.has("memo · editing…"));
    assert_eq!((at(&h, "Delete…"), at(&h, "Read")), saved_auto, "editing: the same places");
    h.click_text("Save");
    assert!(h.wait_for(10.0, |h| h.has("memo · \u{2713} saved")), "said saved");
    assert_eq!((at(&h, "Delete…"), at(&h, "Read")), saved_auto, "just saved: the same places");
    h.click_text("Copy");
    h.frames(2);
    assert!(h.has("\u{2713} copied"));
    assert_eq!(at(&h, "Read"), saved_auto.1, "copied: Read stays");
    // A file: unsaved, saved.
    let file = h.dir.join("f.txt");
    std::fs::write(&file, "a").unwrap();
    h.app.open_file("local", &file.display().to_string().replace('\\', "/"), 1);
    assert!(h.wait_for(10.0, |h| h.app.tab_doc(h.app.win.editor.active).is_some_and(|f| f.text == "a" && !f.loading) && h.has("Reload")), "opened");
    let clean = at(&h, "Reload");
    let i = h.app.win.editor.active;
    h.app.model.docs[h.app.win.editor.tabs[i].doc].text.push('b');
    h.app.model.docs[h.app.win.editor.tabs[i].doc].dirty = true;
    h.frames(2);
    assert!(h.has("\u{25cf} unsaved"));
    assert_eq!(at(&h, "Reload"), clean, "unsaved: Reload stays");
}

/// The composer sends its line on Enter and closes; written to run, it
/// is not asked about as a paste (its text, then its Enter, with no
/// bracketed paste too).
#[test]
fn the_composer_sends_on_enter() {
    let mut h = Harness::new(json!({}));
    let pane = h.app.active_pane_id().unwrap();
    h.frames(3);
    h.app.model.panes.get_mut(&pane).unwrap().term.bracketed_paste = false;
    h.app.model.panes.get_mut(&pane).unwrap().sent_log.clear();
    h.command("composer");
    h.type_text("echo hi");
    h.app.model.panes.get_mut(&pane).unwrap().composer.as_mut().unwrap().text.push_str("\necho two");
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.model.panes[&pane].composer.is_none(), "closed after sending");
    assert!(h.app.win.paste_ask.is_none(), "not asked");
    assert!(String::from_utf8_lossy(&h.app.model.panes[&pane].sent_log).ends_with("echo hi\recho two\r"), "its text, then its Enter");
}

/// Side panels and editors can be split into more, each a panel of its own.
#[test]
fn panels_split() {
    use crate::app::Region;
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    let file = h.dir.join("a.txt");
    std::fs::write(&file, "x").unwrap();
    h.app.open_file("local", &file.display().to_string().replace('\\', "/"), 1);
    h.frames(3);
    let count = |h: &Harness, region: Region| h.app.win.panel_rects.keys().filter(|p| p.region == region).count();
    assert_eq!((count(&h, Region::Side), count(&h, Region::Editor)), (1, 1));
    h.command("split_side_down");
    h.command("split_editor_right");
    h.frames(2);
    assert_eq!((count(&h, Region::Side), count(&h, Region::Editor)), (2, 2));
    let rects: Vec<egui::Rect> = h.app.win.panel_rects.values().copied().collect();
    for (i, a) in rects.iter().enumerate() {
        assert!(a.width() > 40.0 && a.height() > 40.0, "every panel has room: {a:?}");
        for b in &rects[i + 1..] {
            assert!(a.intersect(*b).area() < 1.0, "panels don't overlap: {a:?} {b:?}");
        }
    }
}

/// Procs lists this PC's processes (it said "remote only" before), found
/// by what is shown (not the row's JSON: a quote matched every row), the
/// count said, every row there (it stopped at 400).
#[test]
fn procs_lists_this_pc() {
    use crate::app::SideTab;
    let mut h = Harness::new(json!({"sidebar": true, "session": [{"t": "Pane", "host": "local", "cwd": null}]}));
    h.app.win.side.tab = SideTab::Procs;
    h.app.win.state.side_tabs.insert(0, SideTab::Procs);
    assert!(h.wait_for(90.0, |h| h.shows("PID") && h.app.win.side.procs.as_ref().is_some_and(|p| p.as_ref().is_ok_and(|rows| rows.len() > 5))), "the list arrived: {:?}", h.app.win.side.procs.as_ref().map(|p| p.as_ref().map(|r| r.len())));
    assert!(!h.shows("remote agent"), "no \"connect to an ssh host\" note");
    let me = std::process::id().to_string();
    h.app.win.side.procs_filter = me.clone();
    h.frames(3);
    assert!(h.has(&me), "this very process is in the list, by its pid");
    let all = h.app.win.side.procs.as_ref().unwrap().as_ref().unwrap().len();
    assert!(h.shows(&format!(" of {all} processes")), "the count said");
    // Rows of our own (until the next look, 3 s on): a Windows path found
    // as typed (\\ in the JSON); a CPU figure, not shown in the text
    // matched, and the JSON's quotes find nothing.
    h.app.win.side.procs = Some(Ok(vec![json!([7, 1, "me", 2.5, 0.1, 0, r"C:\Windows\a.exe -x"]), json!([8, 1, "me", 0.0, 0.1, 0, "b"])]));
    h.app.win.side.procs_at = Some(crate::Instant::now());
    h.app.win.side.procs_filter = r"C:\Windows".into();
    h.frames(2);
    assert!(h.shows("1 of 2 processes") && h.shows(r"C:\"), "the path as typed");
    for q in ["2.5", "\""] {
        h.app.win.side.procs_filter = q.into();
        h.frames(2);
        assert!(h.shows("no process matches"), "{q}: not the JSON");
    }
}

/// Two Files panels side by side: a file's "Send to" offers the folder the
/// other panel shows, and copies it there.
#[test]
fn send_to_the_other_files_panel() {
    use crate::app::SideTab;
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    let (root, dir) = files_on(&mut h, &["a.txt"]);
    let other = format!("{dir}/sub");
    h.command("split_side_down");
    let n = *h.app.win.side_views.keys().max().expect("the new panel has a view of its own");
    h.app.win.state.side_tabs.insert(n, SideTab::Files);
    h.app.win.side_views.get_mut(&n).unwrap().root = Some(("local".into(), other.clone()));
    h.frames(4);
    let row = h.at_exact("a.txt");
    h.right_click(row);
    h.click_text("Send to");
    h.frames(2);
    assert!(h.shows(&format!("local:{other}")), "the other panel's folder is offered; shown: {:?}", h.texts.iter().map(|t| &t.0).filter(|t| t.contains("local") || t.contains("open another")).collect::<Vec<_>>());
    h.click_text(&format!("local:{other}"));
    assert!(h.wait_for(20.0, |_| root.join("sub/a.txt").is_file()), "copied there");
    assert_eq!(std::fs::read_to_string(root.join("sub/a.txt")).unwrap(), "a.txt text");
}

/// Not a test of right or wrong: how long a frame takes in a few heavy
/// situations, to find what is worth making faster. Run with
/// `cargo test -p weft frame_times -- --ignored --nocapture`.
#[test]
#[ignore]
fn frame_times() {
    fn per_frame(h: &mut Harness, n: usize) -> f64 {
        h.frames(5);
        let t = std::time::Instant::now();
        h.frames(n);
        t.elapsed().as_secs_f64() * 1000.0 / n as f64
    }
    let p = |f: &std::path::Path| f.display().to_string().replace('\\', "/");
    let mut h = Harness::new(json!({"sidebar": false}));
    println!("idle terminal                  {:7.2} ms/frame", per_frame(&mut h, 60));

    // A long scrollback.
    let pane = h.app.active_pane_id().unwrap();
    {
        let pn = h.app.model.panes.get_mut(&pane).unwrap();
        let mut text = String::new();
        for i in 0..50_000 {
            text.push_str(&format!("line {i} of output, some words to fill the row and wrap now and then\r\n"));
        }
        pn.parser.advance(&mut pn.term, text.as_bytes());
    }
    println!("50 000 lines of scrollback     {:7.2} ms/frame", per_frame(&mut h, 60));
    h.command("find");
    h.type_text("line 4999");
    println!("  with a scrollback search     {:7.2} ms/frame", per_frame(&mut h, 30));
    h.key(Key::Escape, Modifiers::NONE);

    // A big source file, and a big markdown file with tables.
    let src = h.dir.join("big.rs");
    std::fs::write(&src, (0..8000).map(|i| format!("fn f{i}(a: u32) -> u32 {{ a + {i} }} // comment {i}\n")).collect::<String>()).unwrap();
    h.app.open_file("local", &p(&src), 1);
    assert!(h.wait_for(30.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)));
    println!("8 000-line source file         {:7.2} ms/frame", per_frame(&mut h, 30));
    {
        // Where that goes: the parts of laying the file out, one by one.
        let text = h.app.model.docs[h.app.win.editor.tabs[0].doc].text.clone();
        let font = egui::FontId::monospace(14.0);
        let state = Default::default();
        let job = std::sync::Arc::new(crate::highlight::layout(&text, "rs", font.clone(), &[], None, &state, &h.ctx));
        let time = |what: &str, f: &mut dyn FnMut()| {
            let t = std::time::Instant::now();
            for _ in 0..20 {
                f();
            }
            println!("    {what:34} {:7.2} ms", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
        };
        println!("    sections in the job: {}", job.sections.len());
        time("hash of the text", &mut || {
            use std::hash::{Hash, Hasher};
            let mut s = std::collections::hash_map::DefaultHasher::new();
            text.hash(&mut s);
            std::hint::black_box(s.finish());
        });
        time("clone of the job", &mut || {
            std::hint::black_box((*job).clone());
        });
        time("layout_job (cached galley)", &mut || {
            std::hint::black_box(h.ctx.fonts(|f| f.layout_job((*job).clone())));
        });
        time("line numbers text", &mut || {
            let nums: String = (1..=8000).map(|n| format!("{n:>4}\n")).collect();
            std::hint::black_box(nums);
        });
        time("count of newlines", &mut || {
            std::hint::black_box(text.matches('\n').count());
        });
    }
    let md = h.dir.join("big.md");
    let mut text = String::new();
    for i in 0..300 {
        text.push_str(&format!("## Section {i}\n\nSome *text* with `code` and a [link](x).\n\n| a | b | c |\n|---|---|---|\n| {i} | two | three |\n| x | y | z |\n\n"));
    }
    std::fs::write(&md, text).unwrap();
    h.app.open_file("local", &p(&md), 1);
    assert!(h.wait_for(30.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)));
    println!("markdown, 300 tables           {:7.2} ms/frame", per_frame(&mut h, 30));

    // Files: a folder of 3 000 entries; then the other side tabs.
    let big = h.dir.join("many");
    std::fs::create_dir_all(&big).unwrap();
    for i in 0..3000 {
        std::fs::write(big.join(format!("file-{i:04}.txt")), "needle\n").unwrap();
    }
    h.app.win.state.sidebar = true;
    h.app.win.side.follow = false;
    h.app.set_root("local", &p(&big));
    assert!(h.wait_for(30.0, |h| h.has("file-0000.txt")));
    println!("Files, 3 000 entries           {:7.2} ms/frame", per_frame(&mut h, 30));
    h.app.win.side.tab = crate::app::SideTab::History;
    h.app.win.state.side_tabs.insert(0, crate::app::SideTab::History);
    println!("History tab                    {:7.2} ms/frame", per_frame(&mut h, 30));
    h.app.win.side.tab = crate::app::SideTab::Procs;
    h.app.win.state.side_tabs.insert(0, crate::app::SideTab::Procs);
    println!("Procs tab (no agent)           {:7.2} ms/frame", per_frame(&mut h, 30));
    println!("    procs: {:?}; toasts {}; texts on screen {}", h.app.win.side.procs.as_ref().map(|p| p.as_ref().map(|r| r.len()).map_err(|e| e.clone())), h.app.win.toasts.len(), h.texts.len());
    h.app.win.editor.visible = false;
    println!("    the same, editor hidden    {:7.2} ms/frame", per_frame(&mut h, 30));
    h.app.win.state.sidebar = false;
    println!("    and the side panel hidden  {:7.2} ms/frame", per_frame(&mut h, 30));
    drop(h);
    let mut h = Harness::new(json!({"sidebar": true, "session": [{"t": "Pane", "host": "local", "cwd": null}]}));
    h.app.win.side.tab = crate::app::SideTab::Procs;
    h.app.win.state.side_tabs.insert(0, crate::app::SideTab::Procs);
    assert!(h.wait_for(30.0, |h| h.app.win.side.procs.as_ref().is_some_and(|p| p.is_ok())));
    println!("Procs tab, this PC ({} rows)  {:7.2} ms/frame", h.app.win.side.procs.as_ref().unwrap().as_ref().unwrap().len(), per_frame(&mut h, 60));
}

/// A file in the editor is laid out when it changes, not once a frame (a
/// big source file cost 12 ms every frame). New fonts (the scale changed)
/// lay it out again: what was kept points into the old font atlas.
#[test]
fn the_editor_lays_a_file_out_once() {
    use crate::ui_panels::editor_layouts;
    let mut h = Harness::new(json!({}));
    for (name, text) in [("big.rs", "fn main() {\n    let x = 1;\n}\n".repeat(400)), ("big.md", "# Title\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\ntext\n".repeat(60))] {
        let file = h.dir.join(name);
        std::fs::write(&file, text).unwrap();
        let path = file.display().to_string().replace('\\', "/");
        h.app.open_file("local", &path, 1);
        assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)), "opened");
        // Let the highlighting and the table widths settle.
        // (The colours arrive from a thread all tests share: wait until a
        // stretch of frames passes without them changing anything.)
        let mut settled = usize::MAX;
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            h.frames(10);
            settled = editor_layouts();
            h.frames(30);
            if editor_layouts() == settled {
                break;
            }
        }
        assert_eq!(editor_layouts(), settled, "{name}: 30 frames with nothing changed lay nothing out");
        // A change is laid out, and shows.
        let i = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
        h.app.model.docs[h.app.win.editor.tabs[i].doc].text.insert_str(0, "changed_here ");
        h.frames(3);
        let edited = editor_layouts();
        assert!(edited > settled, "{name}: an edit is laid out");
        assert!(h.shows("changed_here"), "{name}: and drawn");
        // New fonts: laid out again.
        let scale = h.ctx.pixels_per_point();
        h.ctx.set_pixels_per_point(scale * 1.25);
        h.frames(3);
        assert!(editor_layouts() > edited, "{name}: new fonts, a new layout");
        h.ctx.set_pixels_per_point(scale);
        h.frames(3);
        h.app.close_files(i, crate::app::CloseWhich::This);
    }
}

/// The Settings window (palette: Settings…): a checkbox is applied and
/// saved at once; a host kept is forgotten on a second press; Advanced
/// applies settings.json's text, says where it is not valid, and names a
/// setting weft does not know.
#[test]
fn the_settings_window_changes_settings() {
    let serial = "me@box:/dev/ttyUSB0";
    let mut h = Harness::new(json!({"profiles": [
        {"name": "me@box", "kind": "ssh", "target": "me@box"},
        {"name": serial, "kind": "serial", "via": "me@box", "port": "/dev/ttyUSB0", "baud": 115200}
    ]}));
    let file = h.dir.join("settings.json");
    let on_disk = |k: &str| -> serde_json::Value { serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&file).unwrap()).unwrap()[k].clone() };
    h.command("settings");
    h.frames(3);
    assert!(!h.app.model.settings.show_hidden);
    h.click_text("Show hidden files");
    h.frames(2);
    assert!(h.app.model.settings.show_hidden, "applied");
    assert_eq!(on_disk("show_hidden"), json!(true), "and saved");
    // Hosts: Forget, then Forget again.
    h.click_text("Hosts");
    h.frames(2);
    let row = h.find("serial console /dev/ttyUSB0").expect("the serial console listed");
    let forget = |h: &Harness| h.texts.iter().filter(|(t, _)| t.starts_with("Forget")).map(|(_, r)| r.center()).min_by(|a, b| (a.y - row.center().y).abs().total_cmp(&(b.y - row.center().y).abs())).unwrap();
    h.click(forget(&h));
    h.frames(2);
    assert_eq!(h.app.model.settings.profiles.len(), 2, "once: asked again");
    assert!(h.has("Forget? again"));
    h.click(forget(&h));
    h.frames(2);
    assert_eq!(h.app.model.settings.profiles.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["me@box"], "forgotten");
    assert_eq!(on_disk("profiles").as_array().map(|a| a.len()), Some(1), "and saved");
    // Advanced: settings.json's text, applied.
    h.click_text("Advanced (settings.json)");
    h.frames(2);
    let set = |h: &mut Harness, text: String| h.app.model.settings_window.as_mut().unwrap().text = text;
    let text = h.app.model.settings_window.as_ref().unwrap().text.clone();
    assert!(!text.contains("\"session\""), "the session is not shown");
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["font_size"] = json!(20.0);
    set(&mut h, serde_json::to_string_pretty(&v).unwrap());
    h.frames(1);
    h.click(h.at_exact("Apply"));
    h.frames(2);
    assert_eq!(h.app.model.settings.font_size, 20.0, "applied");
    assert_eq!(on_disk("font_size"), json!(20.0), "and saved");
    assert!(on_disk("session").is_null(), "the tabs are state.json's");
    set(&mut h, "{ \"font_size\": ".into());
    h.frames(1);
    h.click(h.at_exact("Apply"));
    h.frames(2);
    assert!(h.app.model.settings_window.as_ref().unwrap().error.as_deref().is_some_and(|e| e.contains("line")), "where it is not valid");
    assert_eq!(h.app.model.settings.font_size, 20.0, "nothing applied");
    set(&mut h, "{ \"font_size\": 16, \"fnot_size\": 3 }".into());
    h.frames(1);
    h.click(h.at_exact("Apply"));
    h.frames(2);
    assert_eq!(h.app.model.settings.font_size, 16.0);
    assert!(h.app.model.settings_window.as_ref().unwrap().notes.iter().any(|n| n.contains("fnot_size")), "an unknown name said");
}

/// settings.json changed outside weft (another editor) is read within a
/// second and applied, not written over; weft's own part is not in it
/// (state.json). Not valid (being edited), weft writes nothing to it and
/// says so once; valid again, it is taken.
#[test]
fn settings_json_changed_outside_is_taken() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("settings.json");
    h.app.save_settings();
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(v.get("session").is_none(), "the tabs are not in settings.json");
    v["font_size"] = json!(18.0);
    v["show_hidden"] = json!(true);
    let edited = serde_json::to_string_pretty(&v).unwrap();
    std::fs::write(&file, &edited).unwrap();
    h.app.poll_prefs_now();
    assert_eq!((h.app.model.settings.font_size, h.app.model.settings.show_hidden), (18.0, true), "taken");
    h.command("new_tab");
    h.app.autosave_settings();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), edited, "not written over (a new tab is state.json's)");
    assert_eq!(tabs_in_state(&h.dir), Some(2), "the tabs in state.json");
    // Being edited: not valid for a while.
    std::fs::write(&file, "{ \"font_size\": ").unwrap();
    h.app.poll_prefs_now();
    assert!(h.app.model.prefs.bad.is_none(), "once: maybe an editor saving it");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    h.app.poll_prefs_now();
    assert!(h.app.model.prefs.bad.is_some(), "the same a second later: known");
    // Undone back to what weft had: valid again.
    std::fs::write(&file, &edited).unwrap();
    h.app.poll_prefs_now();
    assert!(h.app.model.prefs.bad.is_none(), "undone: valid again");
    std::fs::write(&file, "{ \"font_size\": ").unwrap();
    h.app.poll_prefs_now();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    h.app.poll_prefs_now();
    assert!(h.app.model.prefs.bad.is_some());
    assert_eq!(h.app.model.settings.font_size, 18.0, "the settings kept");
    h.app.model.settings.ui_scale = 1.5;
    h.app.save_settings();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ \"font_size\": ", "nothing written to it");
    // Valid again.
    std::fs::write(&file, "{ \"font_size\": 13 }").unwrap();
    h.app.poll_prefs_now();
    assert!(h.app.model.prefs.bad.is_none());
    assert_eq!(h.app.model.settings.font_size, 13.0, "taken");
}

/// A setting set back to empty (the login shell again) leaves the file
/// too (an empty one is not written, so it was kept as it was); an editor
/// saving settings.json, read empty for a moment, is not taken for the
/// defaults; settings.json to open in the editor, made if there is none.
#[test]
fn settings_json_edge_cases() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("settings.json");
    let on_disk = |f: &std::path::Path| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap() };
    h.app.model.settings.unix_shell = "zsh".into();
    h.app.save_settings();
    assert_eq!(on_disk(&file)["unix_shell"], json!("zsh"));
    h.app.model.settings.unix_shell.clear();
    h.app.save_settings();
    assert!(on_disk(&file).get("unix_shell").is_none(), "gone from the file too");
    // An editor saving: empty for a moment.
    h.app.model.settings.font_size = 17.0;
    h.app.save_settings();
    std::fs::write(&file, "").unwrap();
    h.app.poll_prefs_now();
    assert_eq!(h.app.model.settings.font_size, 17.0, "not the defaults");
    let v = json!({"font_size": 22.0});
    std::fs::write(&file, v.to_string()).unwrap();
    h.app.poll_prefs_now();
    assert_eq!(h.app.model.settings.font_size, 22.0, "then what it saved");
    // A value not of its kind: said, not applied, nothing written over it.
    std::fs::write(&file, "{ \"font_size\": \"big\" }").unwrap();
    h.app.poll_prefs_now();
    assert!(h.app.model.prefs.bad.is_some(), "said");
    assert_eq!(h.app.model.settings.font_size, 22.0, "not applied");
    h.app.model.settings.ui_scale = 1.2;
    h.app.save_settings();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ \"font_size\": \"big\" }", "nothing written over it");
    std::fs::write(&file, "{ \"font_size\": 23 }").unwrap();
    h.app.poll_prefs_now();
    assert_eq!((h.app.model.prefs.bad.is_none(), h.app.model.settings.font_size), (true, 23.0), "fixed: taken");
    // None: made to open.
    std::fs::remove_file(&file).unwrap();
    h.command("settings_file");
    assert!(file.exists(), "made");
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.path.ends_with("settings.json") && !f.loading)), "opened");
}

/// A setting changed outside and another in weft before weft read the
/// file: each kept, neither lost; then quiet (nothing read or written
/// again). A file with a BOM, compact, is read.
#[test]
fn settings_json_and_weft_both_changed_keep_both() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("settings.json");
    h.app.save_settings();
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["show_hidden"] = json!(true);
    std::fs::write(&file, format!("\u{feff}{}", serde_json::to_string(&v).unwrap())).unwrap();
    // weft's own change, the file not read yet.
    h.app.model.settings.font_size = 21.0;
    h.app.save_settings();
    assert_eq!((h.app.model.settings.show_hidden, h.app.model.settings.font_size), (true, 21.0), "both");
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!((saved["show_hidden"].clone(), saved["font_size"].clone()), (json!(true), json!(21.0)), "both saved");
    let written = std::fs::read_to_string(&file).unwrap();
    h.app.poll_prefs_now();
    h.app.autosave_settings();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written, "quiet after");
    assert_eq!(h.app.model.settings.font_size, 21.0);
}

/// settings.json changed outside to a number weft holds as f32 (1.3 for
/// the window scale): taken; Advanced's Apply puts over only what its text
/// changed (a host kept meanwhile stays).
#[test]
fn settings_merges_go_by_what_changed() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("settings.json");
    h.app.model.settings.ui_scale = 1.1;
    h.app.save_settings();
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["ui_scale"] = json!(1.3);
    std::fs::write(&file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    h.app.poll_prefs_now();
    h.app.save_settings();
    assert!((h.app.model.settings.ui_scale - 1.3).abs() < 1e-6, "taken: {}", h.app.model.settings.ui_scale);
    // Advanced: the text edited; a host kept meanwhile.
    h.command("settings");
    h.frames(2);
    h.click_text("Advanced (settings.json)");
    h.frames(2);
    let text = h.app.model.settings_window.as_ref().unwrap().text.clone();
    let mut t: serde_json::Value = serde_json::from_str(&text).unwrap();
    t["font_size"] = json!(19.0);
    h.app.model.settings_window.as_mut().unwrap().text = serde_json::to_string_pretty(&t).unwrap();
    h.app.model.settings.profiles.push(crate::host::Profile { name: "kept@meanwhile".into(), kind: crate::host::HostKind::Ssh { target: "kept@meanwhile".into(), args: Vec::new(), shell: Default::default(), plain: false, x11: false } });
    h.frames(1);
    h.click(h.at_exact("Apply"));
    h.frames(2);
    assert_eq!(h.app.model.settings.font_size, 19.0, "the edit");
    assert!(h.app.model.settings.profiles.iter().any(|p| p.name == "kept@meanwhile"), "the host kept meanwhile stays");
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved["font_size"], json!(19.0), "saved");
}

/// The Settings window's changes need more than the value: Files told to
/// follow or not, keys bound; a host a tab uses is not forgotten.
#[test]
fn the_settings_window_takes_effect() {
    let mut h = Harness::new(json!({"profiles": [{"name": "t2", "kind": "custom", "pty": [crate::testkit::py(), "-c", "import time; time.sleep(60)"], "agent": [crate::testkit::py(), "-c", "0"]}]}));
    h.app.new_tab("t2", None);
    h.frames(2);
    h.command("settings");
    h.frames(3);
    let follow = h.app.win.side.follow;
    h.click_text("Files follows the terminal's folder");
    h.frames(2);
    assert_eq!((h.app.model.settings.follow_cwd, h.app.win.side.follow), (!follow, !follow), "Files told");
    h.click_text("Hosts");
    h.frames(2);
    let forget = h.texts.iter().find(|(t, _)| t == "Forget").map(|(_, r)| r.center()).expect("Forget");
    h.click(forget);
    h.frames(2);
    h.click(forget);
    h.frames(2);
    assert!(h.app.model.settings.profiles.iter().any(|p| p.name == "t2"), "a tab uses it: kept");
}

/// How many tabs state.json keeps for its window (one window here).
fn tabs_in_state(dir: &std::path::Path) -> Option<usize> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("state.json")).ok()?).ok()?;
    v["windows"].as_object()?.values().next()?["session"].as_array().map(|s| s.len())
}

/// weft run more than once on one data folder (two Apps here, each with
/// its window's lock as a weft process has it): each its own window in
/// state.json; one closed while another runs is kept as closed, and told
/// of once; the last one stays;
/// ended at once (a crash, a shutdown), they all come back — this weft
/// the most recent, the others for main to open — or the last one, or
/// none, by the setting; a restart keeps its window for the new weft; a
/// state.json of one window (0.12.2) is that window.
#[test]
fn each_weft_is_a_window() {
    use crate::app::App;
    use crate::host::DataDir;
    let dir = std::env::temp_dir().join(format!("weft-windows-{}", std::process::id()));
    let fresh = |restore: &str| {
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if !restore.is_empty() {
            std::fs::write(dir.join("settings.json"), json!({"restore_windows": restore}).to_string()).unwrap();
        }
    };
    let open = |wanted: Option<&str>| App::new_in_window(egui::Context::default(), DataDir::at(&dir), wanted, false);
    let windows = || -> serde_json::Map<String, serde_json::Value> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("state.json")).unwrap_or_default()).unwrap_or_default();
        v["windows"].as_object().cloned().unwrap_or_default()
    };
    let end = |mut a: App| a.model.process.lock = None;
    // As the window's × does (frame.rs): saved, left, its lock let go.
    let close = |a: &mut App| {
        a.save_settings();
        crate::instances::leave(&a.model.data, &a.model.process.window_id, a.model.process.handing_over, &mut a.model.process.lock);
    };

    // The windows closed, and those not.
    let marked = |closed: bool| windows().iter().filter(|(_, w)| w.get("closed_at").is_some() == closed).map(|(id, _)| id.clone()).collect::<Vec<_>>();

    // Two at once: a window each; one closed while the other runs: kept as closed.
    fresh("");
    let mut a = open(None);
    a.new_tab("local", None);
    a.save_settings();
    let mut b = open(None);
    assert_ne!(a.model.process.window_id, b.model.process.window_id, "a window each");
    assert_eq!(b.win.tabs.len(), 1, "a new window, not a's");
    b.save_settings();
    assert_eq!(windows().len(), 2);
    let b_id = b.model.process.window_id.clone();
    close(&mut b);
    end(b);
    assert_eq!(marked(true), std::slice::from_ref(&b_id));
    // Not opened, nor told of, by one started while a runs.
    let c = open(None);
    assert!(c.model.process.window_id != b_id && c.model.process.windows_to_open.is_empty(), "closed: not opened again");
    assert!(c.win.closed_windows.is_none());
    end(c);
    let a_id = a.model.process.window_id.clone();
    close(&mut a);
    end(a);
    assert_eq!(marked(false), std::slice::from_ref(&a_id), "the last one stays");
    let mut c = open(None);
    assert_eq!((c.model.process.window_id.clone(), c.win.tabs.len()), (a_id, 2), "and comes back");
    assert!(c.model.process.windows_to_open.is_empty() && c.win.closed_windows.is_some(), "it alone, the other told of");
    // Opened again, in this weft.
    c.reopen_closed(&b_id);
    assert_eq!((c.others.len(), c.others[0].tabs.len(), marked(true).len(), windows().len()), (1, 1, 0, 1));
    end(c);
    // Told of once: not at each start.
    fresh("");
    let mut a = open(None);
    a.save_settings();
    let mut b = open(None);
    b.save_settings();
    close(&mut a);
    end(a);
    close(&mut b);
    end(b);
    for told in [true, false] {
        let mut c = open(None);
        assert_eq!((c.win.closed_windows.is_some(), marked(true).len()), (told, 1));
        close(&mut c);
        end(c);
    }

    // Ended at once: all of them come back.
    fresh("");
    let mut a = open(None);
    a.new_tab("local", None);
    a.save_settings();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let mut b = open(None);
    b.save_settings();
    let (a_id, b_id) = (a.model.process.window_id.clone(), b.model.process.window_id.clone());
    end(a);
    end(b);
    let c = open(None);
    assert_eq!(c.model.process.window_id, b_id, "the most recent here");
    assert_eq!(c.model.process.windows_to_open, vec![a_id.clone()], "the other for main to open");
    // Left to the weft started for it: another starting now does not take it.
    let e = open(None);
    assert!(e.model.process.window_id != a_id && e.model.process.windows_to_open.is_empty(), "not taken by another");
    end(e);
    end(c);
    let d = open(Some(&a_id));
    assert_eq!((d.model.process.window_id.clone(), d.win.tabs.len()), (a_id, 2), "opened as that window");
    end(d);

    // The last one only, or none.
    for (restore, left) in [("last", 1), ("none", 0)] {
        fresh(restore);
        let mut a = open(None);
        a.save_settings();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let mut b = open(None);
        b.save_settings();
        let b_id = b.model.process.window_id.clone();
        end(a);
        end(b);
        let c = open(None);
        assert!(c.model.process.windows_to_open.is_empty(), "{restore}: none to open besides");
        assert_eq!((marked(false).len(), marked(true).len()), (left, 2 - left), "{restore}: the others closed");
        assert!(c.win.closed_windows.is_none(), "{restore}: as it was set, not told of");
        if restore == "last" {
            assert_eq!(c.model.process.window_id, b_id);
        }
        end(c);
    }

    // A restart keeps its window (another weft running or not), and the
    // new weft takes it.
    fresh("");
    let mut a = open(None);
    a.new_tab("local", None);
    let other = open(None);
    a.model.process.handing_over = Some(std::process::id());
    let a_id = a.model.process.window_id.clone();
    close(&mut a);
    end(a);
    assert!(windows().contains_key(&a_id), "kept for the new weft");
    // Another weft started meanwhile does not take it.
    let f = open(None);
    assert_ne!(f.model.process.window_id, a_id, "left to the new weft");
    end(f);
    let n = open(Some(&a_id));
    assert_eq!(n.win.tabs.len(), 2, "the new weft is that window");
    end(n);
    end(other);

    // A restart whose new weft never came (a launcher's build failed: its
    // process ended): the window is free at once, not ten minutes later.
    fresh("");
    let mut a = open(None);
    a.new_tab("local", None);
    let gone = std::process::Command::new(crate::testkit::py()).args(["-c", "0"]).spawn().map(|mut c| {
        let id = c.id();
        let _ = c.wait();
        id
    });
    a.model.process.handing_over = gone.ok();
    let a_id = a.model.process.window_id.clone();
    close(&mut a);
    end(a);
    let f = open(None);
    assert_eq!((f.model.process.window_id.clone(), f.win.tabs.len()), (a_id, 2), "taken: the one to take it over is gone");
    end(f);

    // state.json of one window, from 0.12.2.
    fresh("");
    let here = dir.display().to_string().replace('\\', "/");
    std::fs::write(dir.join("state.json"), json!({"session": [{"t": "Pane", "host": "local", "cwd": here}, {"t": "Pane", "host": "local", "cwd": here}]}).to_string()).unwrap();
    let c = open(None);
    assert_eq!(c.win.tabs.len(), 2, "its tabs");
    assert_eq!(windows().len(), 1, "written as one window at once (not a second one later)");
    let mut c = c;
    c.save_settings();
    assert_eq!(windows().len(), 1, "still one");
    end(c);

    // state.json not JSON: kept as state.json.bad, a new window.
    fresh("");
    std::fs::write(dir.join("state.json"), "{ not json").unwrap();
    let c = open(None);
    assert_eq!(c.win.tabs.len(), 1, "a new window");
    assert!(dir.join("state.json.bad").exists(), "the file kept");
    end(c);
    let _ = std::fs::remove_dir_all(&dir);
}

/// settings.json from before state.json (the tabs in it): they come back,
/// move to state.json, and the old file is kept as settings.json.bak.
/// settings.json not valid as weft starts: the tabs come back all the
/// same (from state.json), and the file is not written over.
#[test]
fn the_tabs_live_in_state_json() {
    let dir = std::env::temp_dir().join(format!("weft-statejson-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let here = dir.display().to_string().replace('\\', "/");
    let old = json!({"font_size": 15.0, "session": [{"t": "Pane", "host": "local", "cwd": here}, {"t": "Pane", "host": "local", "cwd": here}]});
    std::fs::write(dir.join("settings.json"), serde_json::to_string_pretty(&old).unwrap()).unwrap();
    let app = crate::app::App::new_in(egui::Context::default(), crate::host::DataDir::at(dir.clone()));
    assert_eq!((app.win.tabs.len(), app.model.settings.font_size), (2, 15.0), "as before");
    let prefs: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
    assert!(prefs.get("session").is_none() && prefs["font_size"] == json!(15.0), "settings.json: the settings");
    assert_eq!(tabs_in_state(&dir), Some(2), "state.json: the tabs");
    assert!(dir.join("settings.json.bak").exists(), "the old file kept");
    drop(app);
    // settings.json broken: the tabs still come back.
    std::fs::write(dir.join("settings.json"), "{ \"font_size\": 20, }").unwrap();
    let mut app = crate::app::App::new_in(egui::Context::default(), crate::host::DataDir::at(dir.clone()));
    assert!(app.model.prefs.bad.is_some(), "known not valid");
    assert_eq!(app.win.tabs.len(), 2, "the tabs from state.json");
    app.save_settings();
    assert_eq!(std::fs::read_to_string(dir.join("settings.json")).unwrap(), "{ \"font_size\": 20, }", "left as it is");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// weft started on a settings.json with a value not of its kind: fixed
/// under Advanced, the whole file as fixed is used and saved (its hosts
/// and theme kept, not the defaults weft ran on); not said to be valid
/// before it is.
#[test]
fn a_settings_json_fixed_under_advanced_keeps_all_of_it() {
    let dir = std::env::temp_dir().join(format!("weft-advfix-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.json");
    let broken = json!({"font_size": "14", "theme": "nord", "profiles": [{"name": "me@box", "kind": "ssh", "target": "me@box"}]});
    std::fs::write(&file, serde_json::to_string_pretty(&broken).unwrap()).unwrap();
    let mut app = crate::app::App::new_in(egui::Context::default(), crate::host::DataDir::at(dir.clone()));
    assert!(app.model.prefs.bad.is_some(), "known");
    app.poll_prefs_now();
    assert!(app.model.prefs.bad.is_some(), "not taken for valid by a look at it");
    // Fixed under Advanced.
    app.open_settings_window(crate::settings_ui::Page::Advanced);
    let text = app.model.settings_window.as_ref().unwrap().text.clone();
    assert!(text.contains("me@box"), "the file as it is shown");
    let fixed = text.replace("\"14\"", "14");
    let applied = app.apply_settings_text(&fixed);
    assert!(applied.is_ok(), "{applied:?}");
    app.settings_take_over();
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!((saved["font_size"].clone(), saved["theme"].clone()), (json!(14.0), json!("nord")), "all of it");
    assert_eq!(saved["profiles"].as_array().map(|p| p.len()), Some(1), "its hosts kept");
    assert!(dir.join("settings.json.bak").exists(), "the file as it was kept beside");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A host kept while settings.json was not valid (connected meanwhile,
/// its tab open) is not lost when the file is fixed without it.
#[test]
fn a_host_kept_while_settings_json_was_broken_stays() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("settings.json");
    h.app.save_settings();
    std::fs::write(&file, "{ \"font_size\": ").unwrap();
    h.app.poll_prefs_now();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    h.app.poll_prefs_now();
    assert!(h.app.model.prefs.bad.is_some());
    // Kept meanwhile, with a tab on it.
    h.app.model.settings.profiles.push(crate::host::Profile { name: "t3".into(), kind: crate::host::HostKind::Custom { pty: vec![crate::testkit::py().into(), "-c".into(), "import time; time.sleep(60)".into()], agent: vec![crate::testkit::py().into(), "-c".into(), "0".into()], shell: Default::default(), plain: false } });
    h.app.new_tab("t3", None);
    h.frames(2);
    // Fixed outside, without it.
    std::fs::write(&file, "{ \"font_size\": 15 }").unwrap();
    h.app.poll_prefs_now();
    assert_eq!(h.app.model.settings.font_size, 15.0, "the fix taken");
    assert!(h.app.model.settings.profiles.iter().any(|p| p.name == "t3"), "the host a tab uses kept");
    assert!(std::fs::read_to_string(&file).unwrap().contains("\"t3\""), "and saved");
}

/// The same setting changed in weft and in the file before weft read it:
/// the later one wins, whichever that is.
#[test]
fn the_later_change_of_a_setting_wins() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("settings.json");
    h.app.model.settings.font_size = 14.0;
    h.app.save_settings();
    let write_font = |n: f64| {
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        v["font_size"] = json!(n);
        std::fs::write(&file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    };
    // Here first, then the file: the file's.
    h.app.model.settings.font_size = 18.0;
    h.app.poll_prefs_now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    write_font(16.0);
    h.app.poll_prefs_now();
    h.app.save_settings();
    assert_eq!(h.app.model.settings.font_size, 16.0, "the file's, later");
    // The file first, then here: weft's.
    write_font(20.0);
    std::thread::sleep(std::time::Duration::from_millis(50));
    h.app.model.settings.font_size = 22.0;
    h.app.save_settings();
    assert_eq!(h.app.model.settings.font_size, 22.0, "weft's, later");
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved["font_size"], json!(22.0), "and saved");
}

/// settings.json held open by a program that lets others write but not
/// move it over (C's fopen, Python's open): saved all the same, written
/// where it is, the file as it was kept as settings.json.prev.
#[cfg(windows)]
#[test]
fn settings_json_held_open_is_saved_in_place() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("settings.json");
    h.app.save_settings();
    // FILE_SHARE_READ | FILE_SHARE_WRITE, not FILE_SHARE_DELETE.
    let held = std::fs::OpenOptions::new().read(true).share_mode(0x1 | 0x2).open(&file).unwrap();
    h.app.model.settings.font_size = 19.0;
    h.app.save_settings();
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved["font_size"], json!(19.0), "saved where it is");
    assert!(h.dir.join("settings.json.prev").exists(), "the file as it was kept");
    drop(held);
}

/// Hosts added at once in two places (outside, or by another weft, and in
/// this one before it read the file): both kept, one by one, not one list
/// over the other. A settings.json from before state.json with a value not
/// of its kind: its tabs still come back.
#[test]
fn hosts_merge_one_by_one() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("settings.json");
    let host = |n: &str| json!({"name": n, "kind": "ssh", "target": n});
    h.app.save_settings();
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["profiles"].as_array_mut().unwrap().push(host("x@outside"));
    std::fs::write(&file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    // This weft keeps another before it reads the file.
    h.app.model.settings.profiles.push(serde_json::from_value(host("y@here")).unwrap());
    h.app.save_settings();
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let names: Vec<&str> = saved["profiles"].as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert!(names.contains(&"x@outside") && names.contains(&"y@here"), "both: {names:?}");
    assert!(h.app.model.settings.profiles.iter().any(|p| p.name == "x@outside"), "and taken here");
    // Shells for hosts, none before: one set outside, one here, at once.
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["remote_shells"] = json!({"x@outside": "zsh"});
    std::fs::write(&file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    h.app.model.settings.remote_shells.insert("y@here".into(), "fish".into());
    h.app.save_settings();
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved["remote_shells"], json!({"x@outside": "zsh", "y@here": "fish"}), "both shells");
    // Advanced being edited while a host is added outside: kept.
    h.command("settings");
    h.frames(2);
    h.click_text("Advanced (settings.json)");
    h.frames(2);
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["profiles"].as_array_mut().unwrap().push(host("z@meanwhile"));
    std::fs::write(&file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let text = h.app.model.settings_window.as_ref().unwrap().text.clone();
    let mut t: serde_json::Value = serde_json::from_str(&text).unwrap();
    t["font_size"] = json!(18.0);
    h.app.model.settings_window.as_mut().unwrap().text = serde_json::to_string_pretty(&t).unwrap();
    h.frames(1);
    h.click(h.at_exact("Apply"));
    h.frames(2);
    assert_eq!(h.app.model.settings.font_size, 18.0, "the edit");
    assert!(h.app.model.settings.profiles.iter().any(|p| p.name == "z@meanwhile"), "the host added outside kept");
    assert!(std::fs::read_to_string(&file).unwrap().contains("z@meanwhile"), "and in the file");
    drop(h);
    // From before state.json, a value not of its kind.
    let dir = std::env::temp_dir().join(format!("weft-oldbroken-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let here = dir.display().to_string().replace('\\', "/");
    let old = json!({"font_size": "14", "session": [{"t": "Pane", "host": "local", "cwd": here}, {"t": "Pane", "host": "local", "cwd": here}]});
    std::fs::write(dir.join("settings.json"), serde_json::to_string_pretty(&old).unwrap()).unwrap();
    let app = crate::app::App::new_in(egui::Context::default(), crate::host::DataDir::at(dir.clone()));
    assert!(app.model.prefs.bad.is_some());
    assert_eq!(app.win.tabs.len(), 2, "its tabs come back");
    assert!(dir.join("settings.json.bak").exists(), "kept beside");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The timed save writes state.json only when something changed (it
/// wrote it every ten seconds regardless, inside a frame); an asked-for
/// save always writes.
#[test]
fn the_timed_save_writes_only_changes() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("state.json");
    h.app.save_settings();
    std::fs::remove_file(&file).unwrap();
    h.app.autosave_settings();
    assert!(!file.exists(), "nothing changed: nothing written");
    h.command("new_tab");
    h.app.autosave_settings();
    assert_eq!(tabs_in_state(&h.dir), Some(2), "the new tab was written");
    std::fs::remove_file(&file).unwrap();
    h.app.save_settings();
    assert!(file.exists(), "asked for: written");
}

/// A long markdown document: tables scrolled out of view are still there
/// when scrolled to (they are skipped while off screen).
#[test]
fn tables_far_down_a_document_are_drawn_when_reached() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("long.md");
    let mut text = String::new();
    for i in 0..80 {
        text.push_str(&format!("## Section {i}\n\n| key | value |\n|---|---|\n| cell{i}a | cell{i}b |\n\n"));
    }
    std::fs::write(&file, text).unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.has("cell0a")), "the first table is drawn");
    assert!(!h.has("cell79a"), "the last one is far below");
    // To the end of the document.
    let i = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
    let lines = h.app.model.docs[h.app.win.editor.tabs[i].doc].text.lines().count();
    h.app.win.editor.tabs[i].goto = Some(lines);
    assert!(h.wait_for(20.0, |h| h.has("cell79a") && h.has("cell79b")), "the last table, once scrolled to");
    assert!(!h.has("cell0a"), "and the first is out of view");
}

/// weft showing what a program printed: Claude Code's logo (orange, its eye
/// row on a black background), every kind of block character, and lines
/// whose last `|` must stand in one column.
fn logo_harness(font: &str) -> Harness {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let script = std::env::temp_dir().join(format!("weft-logo-{}-{}.py", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    std::fs::write(
        &script,
        r#"import time
E = chr(27)
O = E + "[38;2;215;119;87m"
K = E + "[48;2;0;0;0m"
R = E + "[0m"
print()
print(" " + O + chr(0x2590) + K + chr(0x259b) + chr(0x2588) * 3 + chr(0x259c) + R + O + chr(0x258c) + R + "   Claude Code v2.1.312")
print(O + chr(0x259d) + chr(0x259c) + chr(0x2588) * 5 + chr(0x259b) + chr(0x2598) + R + "  New sessions")
print(O + "  " + chr(0x2598) * 2 + " " + chr(0x259d) * 2 + R + "    2 awaiting input")
print()
print("eighths up   " + "".join(chr(c) for c in range(0x2581, 0x2589)) + "|")
print("eighths left " + "".join(chr(c) for c in range(0x258f, 0x2587, -1)) + "|")
print("shades       " + chr(0x2591) * 2 + chr(0x2592) * 2 + chr(0x2593) * 2 + chr(0x2588) * 2 + "|")
print("bar          " + E + "[48;2;200;0;0m" + chr(0x2588) * 8 + R + "|")
print("MMMMMMMMMMMMMMMMMMMMM|")
print("iiiiiiiiiiiiiiiiiiiii|")
print("0123456789abcdefghijk|")
print("v2.1.312  a.b,c;d:e!?|")
print(chr(0xd55c) * 10 + " |")
print("done", flush=True)
time.sleep(600)
"#,
    )
    .unwrap();
    let prof = json!({"name": "t", "kind": "custom", "pty": [crate::testkit::py(), "-u", script.display().to_string()], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [prof], "term_font": font, "icon_font": "builtin:d2coding"}));
    // (Letter by letter in a font that isn't fixed-width: joined up.)
    assert!(h.wait_for(30.0, |h| h.texts.iter().map(|t| t.0.as_str()).collect::<String>().contains("done")), "the program's output is on screen ({font})");
    h.frames(3);
    h
}

fn test_fonts() -> Vec<(&'static str, String)> {
    let mut fonts = vec![("d2coding", "builtin:d2coding".to_string()), ("hack", "builtin:hack".to_string()), ("jetbrains", "builtin:jetbrains-mono".to_string())];
    // One that is not fixed-width, where the system has it.
    for (name, file) in [("arial", "C:/Windows/Fonts/arial.ttf"), ("dejavu", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf")] {
        if std::path::Path::new(file).is_file() {
            fonts.push((name, file.to_string()));
        }
    }
    fonts
}

/// In every font: the logo's only black is its two eyes (a quarter of a
/// cell each), not a band across it; a row of full blocks hides its
/// background entirely; and the lines' last `|` stand in one column. In
/// pixels, as a window would show them.
#[test]
fn the_logo_and_the_grid_look_right_in_every_font() {
    for (name, font) in test_fonts() {
        let h = logo_harness(&font);
        assert_eq!(h.app.model.settings.term_font, font, "{name} is the font in use");
        let img = h.shot();
        h.save_shot(&format!("logo-{name}"));
        let (cw, ch) = h.ctx.fonts(|f| (crate::theme::cell_width(f, &crate::theme::term_font(h.app.model.settings.font_size)), f.row_height(&crate::theme::term_font(h.app.model.settings.font_size)).ceil()));
        // Black: the eyes' cells' background, and nothing else on screen.
        let black: Vec<(u32, u32)> = img.enumerate_pixels().filter(|(_, _, p)| p.0[0] < 12 && p.0[1] < 12 && p.0[2] < 12).map(|(x, y, _)| (x, y)).collect();
        let quarter = (cw / 2.0) * (ch / 2.0);
        assert!(!black.is_empty(), "{name}: the eyes are there");
        let (x0, x1) = (black.iter().map(|p| p.0).min().unwrap(), black.iter().map(|p| p.0).max().unwrap());
        let (y0, y1) = (black.iter().map(|p| p.1).min().unwrap(), black.iter().map(|p| p.1).max().unwrap());
        assert!((y1 - y0) as f32 <= ch / 2.0 + 1.0, "{name}: black is half a row high at most (a band was a whole row): {} px, row {ch}", y1 - y0 + 1);
        assert!((x1 - x0) as f32 <= cw * 4.5 + 1.0, "{name}: from one eye to the other: {} px, cell {cw}", x1 - x0 + 1);
        let area = black.len() as f32;
        assert!(area > quarter * 1.5 && area < quarter * 2.5, "{name}: two quarter cells of black, {area} px against {quarter} each");
        // Between the eyes it is the logo's orange, not black.
        let mid = img.get_pixel((x0 + x1) / 2, (y0 + y1) / 2).0;
        assert!(mid[0] > 180 && mid[1] > 80 && mid[2] < 140, "{name}: orange between the eyes: {mid:?}");
        // The bar's red background is covered completely.
        let red = img.pixels().filter(|p| p.0[0] > 150 && p.0[1] < 40 && p.0[2] < 40).count();
        assert_eq!(red, 0, "{name}: no red shows around the full blocks");
        // The last `|` of each line: one column.
        // (A run of letters is one text, each letter a cell wide; in a font
        // that isn't fixed-width every letter is a text of its own.)
        let bars: Vec<f32> = h.texts.iter().filter(|(t, r)| r.top() > 100.0 && t.contains('|')).map(|(t, r)| r.left() + t.chars().position(|c| c == '|').unwrap() as f32 * cw).collect();
        assert!(bars.len() >= 8, "{name}: the lines are there: {}", bars.len());
        let (lo, hi) = (bars.iter().cloned().fold(f32::MAX, f32::min), bars.iter().cloned().fold(f32::MIN, f32::max));
        assert!(hi - lo <= cw * 0.6, "{name}: the lines end in one column: {lo} to {hi}, cell {cw}");
    }
}

/// Display test: the window of test screens. Its first page shows the logo
/// with only its eyes black, in pixels; the other pages open and show
/// their lines; Help has a link to it.
#[test]
fn the_display_test_window_shows_its_pages() {
    let mut h = Harness::new(json!({}));
    h.command("help");
    h.frames(2);
    h.click_text("Display test\u{2026}");
    h.frames(3);
    assert_eq!(h.app.win.display_test, Some(0), "opened from Help, on its first page");
    h.app.win.help = None;
    h.frames(3);
    assert!(h.shows("only the two eyes may be black") && h.shows("font: "));
    let img = h.shot();
    h.save_shot("display-test-blocks");
    let (cw, ch) = h.ctx.fonts(|f| (crate::theme::cell_width(f, &crate::theme::term_font(h.app.model.settings.font_size)), f.row_height(&crate::theme::term_font(h.app.model.settings.font_size)).ceil()));
    let black = img.pixels().filter(|p| p.0[0] < 12 && p.0[1] < 12 && p.0[2] < 12).count() as f32;
    let quarter = (cw / 2.0) * (ch / 2.0);
    assert!(black > quarter * 1.5 && black < quarter * 2.5, "two quarter cells of black: {black} px against {quarter} each");
    assert_eq!(img.pixels().filter(|p| p.0[0] > 150 && p.0[1] < 40 && p.0[2] < 40).count(), 0, "no red around the full blocks");
    for (page, line) in [("Colours", "256 colours:"), ("Columns", "Every line ends with a bar"), ("Boxes", "a tree:")] {
        h.click_text(page);
        h.frames(2);
        assert!(h.shows(line), "{page} shows its lines");
        h.save_shot(&format!("display-test-{}", page.to_lowercase()));
    }
    // Columns: the last | of every line in one column.
    h.click_text("Columns");
    h.frames(2);
    let bars: Vec<f32> = h.texts.iter().filter(|(t, _)| t.trim_end().ends_with('|')).map(|(t, r)| r.left() + t.chars().position(|c| c == '|').unwrap() as f32 * cw).collect();
    assert!(bars.len() >= 12, "the lines are there: {}", bars.len());
    let (lo, hi) = (bars.iter().cloned().fold(f32::MAX, f32::min), bars.iter().cloned().fold(f32::MIN, f32::max));
    assert!(hi - lo <= cw * 0.6, "one column: {lo} to {hi}, cell {cw}");
}

/// Frames and trees drawn with box characters are whole, in pixels: a
/// vertical line runs unbroken through the rows it crosses, a horizontal
/// one through its cells, corners meet, and a double frame is two closed
/// lines. (A font's own lines stop short of the row above and below.)
#[test]
fn box_drawing_lines_join() {
    let mut h = Harness::new(json!({}));
    h.command("display_test");
    h.frames(2);
    h.click_text("Boxes");
    h.frames(3);
    let img = h.shot();
    h.save_shot("display-test-boxes");
    let (cw, ch) = h.ctx.fonts(|f| (crate::theme::cell_width(f, &crate::theme::term_font(h.app.model.settings.font_size)), f.row_height(&crate::theme::term_font(h.app.model.settings.font_size)).ceil()));
    // Where the test terminal starts: its first row's text is drawn at the
    // first cell's corner.
    let name = h.texts.iter().find(|(t, _)| t.contains("name")).expect("the table's first row").1;
    let (x0, row1) = (name.left() - cw, name.top());
    let ink = |x: f32, y: f32| {
        let p = img.get_pixel(x.round() as u32, y.round() as u32).0;
        p[0] as u32 + p[1] as u32 + p[2] as u32 > 300
    };
    // Any ink within a pixel or two across a line's width.
    let on_line_v = |x: f32, y: f32| (-2..=2).any(|dx| ink(x + dx as f32, y));
    let on_line_h = |x: f32, y: f32| (-2..=2).any(|dy| ink(x, y + dy as f32));
    // The table's left edge: column 0, from the middle of its top border
    // row (one above "name") to the middle of its bottom border (row 4).
    let left = x0 + cw / 2.0;
    // (To a pixel short of the bottom corner's middle: its line ends there.)
    let (top, bottom) = (row1 - ch / 2.0, row1 + 3.0 * ch + ch / 2.0 - 1.5);
    let mut y = top;
    while y <= bottom {
        assert!(on_line_v(left, y), "the table's left edge is unbroken at y {y} (top {top}, bottom {bottom})");
        y += 1.0;
    }
    // Its top border: from the first corner to the last (21 cells).
    let mut x = left;
    while x <= x0 + 20.0 * cw + cw / 2.0 {
        assert!(on_line_h(x, top), "the table's top border is unbroken at x {x}");
        x += 1.0;
    }
    // The double frame beside it (columns 23 to 35): its left edge is two
    // lines with a gap, each unbroken over the rows.
    // (In the rows of text: where the middle line crosses, the inner line
    // opens to let it in.)
    let dx = x0 + 23.0 * cw + cw / 2.0;
    for row in [row1, row1 + 2.0 * ch] {
        let mut y = row;
        while y < row + ch {
            let cols: Vec<bool> = (-4..=4).map(|o| ink(dx + o as f32, y)).collect();
            let runs = cols.windows(2).filter(|w| !w[0] && w[1]).count() + cols[0] as usize;
            assert_eq!(runs, 2, "the double frame's edge is two lines at y {y}: {cols:?}");
            y += 1.0;
        }
    }
    // And between the rows of text the outer line goes on while the inner
    // one opens: never no line at all.
    let mut y = row1;
    while y < row1 + 3.0 * ch {
        assert!((-4..=4).any(|o| ink(dx + o as f32, y)), "the double frame's outer edge is unbroken at y {y}");
        y += 1.0;
    }
}

/// With Help open beside it, a terminal that is clicked has the keyboard
/// again: Esc is the shell's (vim's), and Help stays. A composer on top
/// closes first, not the Help behind it.
#[test]
fn escape_goes_to_what_has_the_keyboard() {
    let mut h = Harness::new(json!({}));
    let pane = h.app.active_pane_id().unwrap();
    h.command("help");
    h.frames(2);
    let in_terminal = |h: &Harness| h.ctx.memory(|m| m.focused()) == Some(egui::Id::new(("pane", pane)));
    assert!(!in_terminal(&h), "Help has the keyboard when it opens, not the terminal");
    // A click in the terminal, away from the window.
    h.click(egui::pos2(40.0, 700.0));
    h.frames(2);
    assert!(in_terminal(&h), "the terminal has it back");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.help.is_some(), "Esc went to the shell: Help stays open");
    // A composer over it: Esc closes the composer, then Help is still there.
    h.command("composer");
    h.type_text("x");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.model.panes[&pane].composer.is_none() && h.app.win.help.is_some(), "the composer closed, not Help");
    // The palette over it likewise.
    h.command("palette");
    h.frames(2);
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.win.palette.is_none() && h.app.win.help.is_some(), "the palette closed, not Help");
}

/// A selection in one table stays in that table when the table above it
/// scrolls out of view (it was counted among the tables on screen, and
/// jumped to the next one).
#[test]
fn a_table_selection_stays_with_its_table() {
    let mut h = Harness::new(json!({}));
    h.size = egui::vec2(1200.0, 1500.0);
    let file = h.dir.join("three.md");
    let gap = "text\n\n".repeat(14);
    std::fs::write(&file, format!("| a1 | a2 |\n|---|---|\n| a3 | a4 |\n\n{gap}| b1 | b2 |\n|---|---|\n| b3 | b4 |\n\n{gap}| c1 | c2 |\n|---|---|\n| c3 | c4 |\n\n{gap}end\n")).unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.shows("Read") && h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)), "opened");
    h.click_text("Read");
    assert!(h.wait_for(20.0, |h| h.has("a3") && h.has("b3")), "the first two tables are on screen");
    let cell = h.at_exact("b3");
    h.double_click(cell);
    h.frame(vec![Event::Copy]);
    assert_eq!(h.copied.take().as_deref(), Some("b3"));
    // A smaller window, scrolled so the first table is above it.
    h.size = egui::vec2(1200.0, 420.0);
    let i = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
    let line = h.app.model.docs[h.app.win.editor.tabs[i].doc].text.lines().position(|l| l.contains("b1")).unwrap() + 3;
    h.app.win.editor.tabs[i].goto = Some(line);
    assert!(h.wait_for(20.0, |h| h.has("b3") && !h.has("a3")), "the first table is out of view, the second still there");
    h.frame(vec![Event::Copy]);
    assert_eq!(h.copied.take().as_deref(), Some("b3"), "still the second table's cell");
}

/// A selection dragged over a table while editing: the table stays as it
/// was until the button is let go (opened as source under the pointer, it
/// moved the lines, closed again, and flickered at every frame).
#[test]
fn a_drag_over_a_table_does_not_flicker() {
    let mut h = Harness::new(json!({}));
    h.size = egui::vec2(1200.0, 900.0);
    let file = h.dir.join("drag.md");
    std::fs::write(&file, "intro line here\n\n| a1 | a2 |\n|---|---|\n| a3 | a4 |\n| a5 | a6 |\n\nafter the table\n\nlast line\n").unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.has("a3") && h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)), "opened");
    let i = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
    assert!(!h.app.win.editor.tabs[i].read, "editing, not read mode");
    let raw = |h: &Harness| !h.texts.iter().any(|(t, _)| t == "a3");
    // The document's text (one piece): its first line, and below the table.
    let doc = h.texts.iter().find(|(t, _)| t.starts_with("intro line")).map(|(_, r)| *r).unwrap();
    let from = doc.left_top() + egui::vec2(30.0, 6.0);
    h.click(from);
    h.frames(2);
    assert!(!raw(&h), "the table rendered while the cursor is above it");
    // Press, and move down over the table and below it, slowly.
    let doc = h.texts.iter().find(|(t, _)| t.starts_with("intro line")).map(|(_, r)| *r).unwrap();
    let to = doc.left_bottom() + egui::vec2(30.0, -30.0);
    h.now += 1.0;
    h.frame(vec![Event::PointerMoved(from)]);
    h.frame(vec![h.button(from, egui::PointerButton::Primary, true)]);
    let mut seen = Vec::new();
    for k in 1..=24 {
        h.frame(vec![Event::PointerMoved(from + (to - from) * k as f32 / 24.0)]);
        seen.push(raw(&h));
    }
    assert!(seen.iter().all(|r| !r), "the table never opened while dragging: {seen:?}");
    h.frame(vec![h.button(to, egui::PointerButton::Primary, false)]);
    h.frames(2);
    let sel = egui::TextEdit::load_state(&h.ctx, h.app.editor_id(i)).and_then(|s| s.cursor.char_range()).map(|r| (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index)));
    assert!(sel.is_some_and(|(a, b)| b > a + 20), "a selection made over it: {sel:?}");
}

/// A file open in the editor changed by another program: said above it
/// (and its tab), Reload reads it again and the note goes; saved here, no
/// note (its own write is not "changed"); deleted, said too.
#[test]
fn the_editor_says_when_its_file_changed_on_disk() {
    let mut h = Harness::new(json!({}));
    let file = h.dir.join("notes.txt");
    std::fs::write(&file, "one\n").unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading) && h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.text == "one
")), "opened");
    let i = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
    h.frames(3);
    assert!(h.app.model.docs[h.app.win.editor.tabs[i].doc].outdated.is_none() && !h.shows("Changed on disk"));
    // Another program writes it (a later time on disk).
    std::fs::write(&file, "two\n").unwrap();
    let f = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
    f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
    drop(f);
    assert!(h.wait_for(10.0, |h| h.shows("Changed on disk since it was opened.")), "said");
    h.click(h.at_exact("Reload"));
    assert!(h.wait_for(10.0, |h| !h.shows("Changed on disk") && h.app.model.docs[h.app.win.editor.tabs[i].doc].text == "two\n"), "read again, the note gone");
    // Saved here: no note.
    h.app.model.docs[h.app.win.editor.tabs[i].doc].text = "three\n".into();
    h.app.model.docs[h.app.win.editor.tabs[i].doc].dirty = true;
    h.app.save_file(i, false);
    assert!(h.wait_for(10.0, |h| !h.app.model.docs[h.app.win.editor.tabs[i].doc].dirty && !h.app.model.docs[h.app.win.editor.tabs[i].doc].saving), "saved");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < end {
        h.frames(1);
        assert!(!h.shows("Changed on disk"), "its own save is no change");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // Deleted.
    std::fs::remove_file(&file).unwrap();
    assert!(h.wait_for(10.0, |h| h.shows("Deleted on disk")), "said");
}

/// A new weft's searches start as they always did: the Files filter and
/// the palette fuzzy (one mode type for every search, whose own default is
/// text, must not make them text).
#[test]
fn a_new_wefts_searches_start_fuzzy() {
    let s = crate::app::Settings::default();
    assert_eq!((s.find_mode, s.palette_mode), (crate::find::MatchMode::Fuzzy, crate::find::MatchMode::Fuzzy));
    let s: crate::app::Settings = serde_json::from_value(json!({})).unwrap();
    assert_eq!((s.find_mode, s.palette_mode), (crate::find::MatchMode::Fuzzy, crate::find::MatchMode::Fuzzy));
    let s: crate::app::Settings = serde_json::from_value(json!({"find_mode": "Glob"})).unwrap();
    assert_eq!(s.find_mode, crate::find::MatchMode::Glob, "an older settings.json's word");
}

/// Ctrl+V in a full-screen program (vim, nano) is its key: ^V goes to it
/// (vim's block selection, its literal next key), not a paste;
/// Ctrl+Shift+V and Shift+Insert paste there. At a prompt Ctrl+V pastes.
#[test]
fn ctrl_v_is_a_full_screen_programs_own() {
    let mut h = Harness::new(json!({}));
    h.frames(3);
    let id = h.app.active_pane_id().unwrap();
    let p = h.app.model.panes.get_mut(&id).unwrap();
    p.term.feed(&mut p.parser, b"\x1b[?1049h");
    assert!(p.term.alt_active, "a full-screen program's screen");
    p.sent_log.clear();
    let paste = |s: &str| Event::Paste(s.into());
    h.frame_held(vec![paste("pasted")], Modifiers::CTRL);
    h.frames(1);
    let sent = std::mem::take(&mut h.app.model.panes.get_mut(&id).unwrap().sent_log);
    assert!(sent.contains(&0x16) && !String::from_utf8_lossy(&sent).contains("pasted"), "Ctrl+V: ^V to it: {sent:?}");
    h.frame_held(vec![paste("pasted")], Modifiers::CTRL | Modifiers::SHIFT);
    h.frames(1);
    let sent = std::mem::take(&mut h.app.model.panes.get_mut(&id).unwrap().sent_log);
    assert!(String::from_utf8_lossy(&sent).contains("pasted") && !sent.contains(&0x16), "Ctrl+Shift+V pastes: {sent:?}");
    h.frame_held(vec![paste("shift insert")], Modifiers::SHIFT);
    h.frames(1);
    let sent = std::mem::take(&mut h.app.model.panes.get_mut(&id).unwrap().sent_log);
    assert!(String::from_utf8_lossy(&sent).contains("shift insert"), "Shift+Insert pastes");
    // Back at the prompt: Ctrl+V pastes.
    let p = h.app.model.panes.get_mut(&id).unwrap();
    p.term.feed(&mut p.parser, b"\x1b[?1049l");
    h.frame_held(vec![paste("at the prompt")], Modifiers::CTRL);
    h.frames(1);
    let sent = std::mem::take(&mut h.app.model.panes.get_mut(&id).unwrap().sent_log);
    assert!(String::from_utf8_lossy(&sent).contains("at the prompt") && !sent.contains(&0x16), "Ctrl+V pastes at a prompt: {sent:?}");
}

/// Ctrl+V with nothing on the clipboard that is text (empty, a picture):
/// egui drops its press, only the release comes. It is still vim's ^V,
/// copy mode's block; at a prompt weft says there is nothing to paste.
/// After a paste that came, its release sends nothing more.
#[test]
fn ctrl_v_works_whatever_is_copied() {
    let mut h = Harness::new(json!({}));
    h.frames(3);
    let id = h.app.active_pane_id().unwrap();
    let sent = |h: &mut Harness| std::mem::take(&mut h.app.model.panes.get_mut(&id).unwrap().sent_log);
    let release = |m: Modifiers| Event::Key { key: Key::V, physical_key: None, pressed: false, repeat: false, modifiers: m };
    let p = h.app.model.panes.get_mut(&id).unwrap();
    p.term.feed(&mut p.parser, b"[?1049h");
    sent(&mut h);
    // In vim, the clipboard empty: ^V on the release.
    h.frame_held(vec![release(CTRL)], CTRL);
    h.frames(1);
    assert_eq!(sent(&mut h), [0x16], "vim's ^V");
    // A paste that came (text copied): ^V once, nothing on the release.
    h.frame_held(vec![Event::Paste("x".into())], CTRL);
    h.frame_held(vec![release(CTRL)], CTRL);
    h.frames(1);
    assert_eq!(sent(&mut h), [0x16], "once");
    // Ctrl let go before V: its release has no Ctrl, still ^V.
    h.frame_held(vec![], CTRL);
    h.frame_held(vec![release(Modifiers::NONE)], Modifiers::NONE);
    h.frames(1);
    assert_eq!(sent(&mut h), [0x16], "Ctrl let go first");
    // A paste, Ctrl let go first: nothing on the release, and the next
    // Ctrl+V with nothing copied is ^V again.
    h.frame_held(vec![Event::Paste("x".into())], CTRL);
    h.frame_held(vec![release(Modifiers::NONE)], Modifiers::NONE);
    h.frame_held(vec![release(CTRL)], CTRL);
    h.frames(1);
    assert_eq!(sent(&mut h), [0x16, 0x16], "nothing left over");
    // Typed around it in the same frame: in the order pressed.
    h.frame_held(vec![], CTRL);
    h.frame_held(vec![Event::Text("a".into()), release(Modifiers::NONE), Event::Text("b".into())], Modifiers::NONE);
    h.frames(1);
    assert_eq!(sent(&mut h), b"a\x16b", "in order");
    // A v typed is a v.
    h.frame_held(vec![Event::Key { key: Key::V, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }, Event::Text("v".into()), release(Modifiers::NONE)], Modifiers::NONE);
    h.frames(1);
    assert_eq!(sent(&mut h), b"v", "a v");
    // At a prompt: weft's paste, and nothing to paste is said.
    let p = h.app.model.panes.get_mut(&id).unwrap();
    p.term.feed(&mut p.parser, b"[?1049l");
    h.frame_held(vec![release(CTRL)], CTRL);
    h.frames(2);
    assert!(sent(&mut h).is_empty() && h.shows("nothing to paste"), "said, nothing sent");
    // Shift+Delete (egui's cut on Windows): the key, not ^X.
    h.frame_held(vec![Event::Cut], Modifiers::SHIFT);
    h.frames(1);
    assert_eq!(sent(&mut h), b"[3;2~", "Shift+Delete");
    // Copy mode: its block.
    h.app.run_command_id("copy_mode");
    h.frames(1);
    h.frame_held(vec![release(CTRL)], CTRL);
    h.frames(1);
    let p = &h.app.model.panes[&id];
    assert!(p.copy.is_some() && p.sel.is_some_and(|s| s.mode == crate::app::SelMode::Block), "a block");
}

/// A paste that would run line by line (no bracketed paste) is asked
/// about first, as Windows Terminal does: nothing is typed until Enter
/// (counted once seen a moment) pastes; Esc pastes nothing. Bracketed, a
/// few lines paste at once; switched off, nothing is asked.
#[test]
fn a_paste_that_would_run_is_asked_first() {
    let mut h = Harness::new(json!({}));
    h.frames(3);
    let id = h.app.active_pane_id().unwrap();
    let sent = |h: &mut Harness| String::from_utf8_lossy(&std::mem::take(&mut h.app.model.panes.get_mut(&id).unwrap().sent_log)).into_owned();
    let seen = |h: &mut Harness| h.app.win.paste_ask.as_mut().unwrap().quiet.since = Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
    h.app.model.panes.get_mut(&id).unwrap().term.bracketed_paste = false;
    sent(&mut h);
    h.frame_held(vec![Event::Paste("echo one\necho two".into())], CTRL);
    h.frames(2);
    assert!(h.shows("Paste 2 lines?") && sent(&mut h).is_empty(), "asked, nothing typed");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.app.win.paste_ask.is_some() && sent(&mut h).is_empty(), "an Enter at once: no answer");
    seen(&mut h);
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(1);
    assert_eq!(sent(&mut h), "echo one\recho two", "Enter pastes it");
    // A paste while one is asked: not pasted, and said.
    h.frame_held(vec![Event::Paste("one\ntwo".into())], CTRL);
    h.frames(1);
    h.app.paste_or_ask(id, "three\nfour".into());
    assert!(h.app.win.toasts.iter().any(|t| t.text.contains("a paste is waiting")), "said");
    seen(&mut h);
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(1);
    assert!(sent(&mut h).is_empty());
    h.frame_held(vec![Event::Paste("rm -rf build\n".into())], CTRL);
    h.frames(2);
    seen(&mut h);
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(1);
    assert!(h.app.win.paste_ask.is_none() && sent(&mut h).is_empty(), "Esc: nothing");
    // Bracketed: the shell takes it as one, not run.
    h.app.model.panes.get_mut(&id).unwrap().term.bracketed_paste = true;
    h.frame_held(vec![Event::Paste("a\nb".into())], CTRL);
    h.frames(1);
    assert!(h.app.win.paste_ask.is_none() && sent(&mut h).contains("a\rb"), "pasted at once");
    // Switched off: pasted as it is.
    h.app.model.panes.get_mut(&id).unwrap().term.bracketed_paste = false;
    h.app.model.settings.confirm_paste = false;
    h.frame_held(vec![Event::Paste("a\nb".into())], CTRL);
    h.frames(1);
    assert!(h.app.win.paste_ask.is_none() && sent(&mut h) == "a\rb", "off: pasted");
}

/// Ctrl+V in a full-screen program with text copied is the program's
/// ("auto"): said once a run where pasting is (tmux is full screen too).
#[test]
fn ctrl_v_given_to_a_full_screen_program_is_said_once() {
    let mut h = Harness::new(json!({}));
    h.frames(3);
    let id = h.app.active_pane_id().unwrap();
    let p = h.app.model.panes.get_mut(&id).unwrap();
    p.term.feed(&mut p.parser, b"\x1b[?1049h");
    let said = |h: &Harness| h.app.win.toasts.iter().filter(|t| t.text.contains("went to the full-screen program")).count();
    h.frame_held(vec![Event::Paste("x".into())], CTRL);
    h.frames(1);
    assert_eq!(said(&h), 1, "said: {:?}", h.app.win.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    assert!(h.app.win.toasts.iter().any(|t| t.text.contains("To paste: Ctrl+Shift+V")), "where pasting is");
    h.frame_held(vec![Event::Paste("x".into())], CTRL);
    h.frames(1);
    assert_eq!(said(&h), 1, "once");
}

/// The keyboard window: a click on a key opens its menu (who gets it in a
/// terminal, remove), not a removal; its × removes it. A key that types
/// (a letter, Shift+letter) is not taken, and says why; the search field
/// has the keyboard on opening.
#[test]
fn the_keys_window_asks_before_it_removes() {
    let mut h = Harness::new(json!({}));
    h.frames(3);
    h.command("keys");
    h.frames(2);
    h.type_text("split right");
    h.frames(2);
    assert_eq!(h.app.win.keys_window.as_ref().unwrap().query, "split right", "typing searches");
    h.click(h.at_exact("D"));
    h.frames(2);
    assert!(h.shows("Remove this key") && h.app.bindings_of_pub("split_right").len() == 1, "a menu, nothing removed");
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(!h.shows("Remove this key") && h.app.win.keys_window.is_some(), "Esc: the menu closes, not the window");
    h.click(h.at_exact("D"));
    h.frames(2);
    h.click_text("the program: weft does nothing");
    h.frames(2);
    assert_eq!(h.app.bindings_of_pub("split_right")[0].1, crate::app::KeyPass::Program, "chosen in the menu");
    h.click(h.at_exact("D"));
    h.frames(2);
    h.click_text("Remove this key");
    h.frames(2);
    assert!(h.app.bindings_of_pub("split_right").is_empty(), "removed");
    // A key that types: not taken.
    h.app.win.keys_window.as_mut().unwrap().capture = Some("split_right");
    h.key(Key::A, Modifiers::SHIFT);
    h.frames(2);
    assert!(h.app.bindings_of_pub("split_right").is_empty() && h.shows("types: add Ctrl or Alt"), "said why");
    h.key(Key::F7, Modifiers::NONE);
    h.frames(1);
    assert_eq!(h.app.bindings_of_pub("split_right")[0].0, "F7", "an F key alone is");
}

/// A toast stays while the pointer is on it, a click closes it; an error
/// stays until clicked, a note goes after a while.
#[test]
fn toasts_stay_while_read() {
    use crate::app::ToastKind;
    let mut h = Harness::new(json!({}));
    h.frames(3);
    h.app.toast("a note", ToastKind::Info);
    h.app.toast("an error", ToastKind::Error);
    h.frames(2);
    for t in &mut h.app.win.toasts {
        t.at -= std::time::Duration::from_secs(60);
    }
    h.frames(2);
    assert!(!h.shows("a note") && h.shows("an error"), "the error stays");
    h.click_text("an error");
    h.frames(2);
    assert!(h.app.win.toasts.is_empty(), "clicked: closed");
    h.app.toast("kept error", ToastKind::Error);
    for n in 0..6 {
        h.app.toast(format!("note {n}"), ToastKind::Info);
    }
    assert!(h.app.win.toasts.iter().any(|t| t.text == "kept error"), "notes make room before an error");
    h.app.win.toasts.clear();
    h.app.toast("read me", ToastKind::Info);
    h.frames(2);
    h.app.win.toasts[0].at -= std::time::Duration::from_secs(3);
    h.hover(h.at("read me"));
    h.frames(1);
    assert!(h.app.win.toasts[0].at.elapsed() < std::time::Duration::from_secs(1), "its time starts again while hovered");
}

/// Settings opens on Ctrl+, (⌘, on a Mac) as in other terminals and
/// closes on Esc like weft's other windows; settings.json edited and not
/// applied keeps it open.
#[test]
fn settings_opens_on_ctrl_comma_and_closes_on_esc() {
    let mut h = Harness::new(json!({}));
    h.frames(3);
    h.key(Key::Comma, CTRL);
    h.frames(2);
    assert!(h.app.model.settings_window.is_some(), "opened");
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(1);
    assert!(h.app.model.settings_window.is_none(), "closed");
    h.key(Key::Comma, CTRL);
    h.frames(2);
    h.app.model.settings_window.as_mut().unwrap().text.push(' ');
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(1);
    assert!(h.app.model.settings_window.is_some(), "an edit not applied stays");
}

/// Each of weft's keys says who gets it in a terminal (settings "keys"):
/// a key given to the program ("program") reaches it and its command does
/// not run; paste's Ctrl+V is "auto" unless said (^V in vim), "program" ^V
/// at a prompt too, "weft" a paste in vim too; a key taken off paste is the
/// program's; paste on a key with no text (F5) asks the clipboard. An
/// older list of keys is read as weft's; outside a terminal the keys are
/// weft's.
#[test]
fn each_key_says_who_gets_it_in_a_terminal() {
    use crate::app::KeyPass::*;
    use crate::ui_panels::Cmd;
    // Read and written: a list (all weft's), or each key with its own.
    let s: crate::app::Settings = serde_json::from_value(json!({"keys": {"new_tab": ["Ctrl+T"], "paste": {"Ctrl+V": "program", "Ctrl+Shift+V": "weft"}}})).unwrap();
    assert_eq!(s.keys["new_tab"].keys(), [("Ctrl+T".to_string(), Weft)]);
    assert_eq!(serde_json::to_value(&s).unwrap()["keys"]["paste"], json!({"Ctrl+V": "program", "Ctrl+Shift+V": "weft"}));
    assert_eq!(crate::app::KeyList::of(vec![("Ctrl+T".into(), Weft)]), crate::app::KeyList::Keys(vec!["Ctrl+T".into()]), "all weft's: the plain list");
    // The defaults: paste's Ctrl+V auto, the rest weft's.
    let h = Harness::new(json!({}));
    let k = |s: &str| crate::keys::Shortcut::parse(s).unwrap();
    assert_eq!((h.app.pass_of(Cmd::Paste, &k("Ctrl+V")), h.app.pass_of(Cmd::Paste, &k("Ctrl+Shift+V")), h.app.pass_of(Cmd::NewTab, &k("Ctrl+Shift+T"))), (Auto, Weft, Weft));
    drop(h);
    let mut h = Harness::new(json!({"keys": {"paste": {"Ctrl+V": "program", "Ctrl+Shift+V": "weft", "Shift+Insert": "weft"}, "new_tab": {"Ctrl+Shift+T": "program"}}}));
    h.frames(3);
    let id = h.app.active_pane_id().unwrap();
    let tabs = h.app.win.tabs.len();
    let cmd = Modifiers { mac_cmd: true, command: true, ..Modifiers::NONE };
    assert!(crate::ui_panels::key_to_app(&h.app.model.keys.pass, Key::V, CTRL, false) && !crate::ui_panels::key_to_app(&h.app.model.keys.pass, Key::V, cmd, true), "⌘V (macOS) is a paste still: a terminal has no ⌘");
    let sent = |h: &mut Harness| std::mem::take(&mut h.app.model.panes.get_mut(&id).unwrap().sent_log);
    sent(&mut h);
    h.key(Key::T, CTRL_SHIFT);
    h.frames(1);
    let out = sent(&mut h);
    assert_eq!(h.app.win.tabs.len(), tabs, "no new tab");
    assert!(out.contains(&0x14), "Ctrl+Shift+T reached the program: {out:?}");
    h.frame_held(vec![Event::Paste("pasted".into())], Modifiers::CTRL);
    h.frames(1);
    let out = sent(&mut h);
    assert!(out.contains(&0x16) && !String::from_utf8_lossy(&out).contains("pasted"), "Ctrl+V \"program\": ^V at a prompt: {out:?}");
    h.frame_held(vec![Event::Paste("both".into())], Modifiers::CTRL | Modifiers::SHIFT);
    h.frames(1);
    let out = sent(&mut h);
    assert!(String::from_utf8_lossy(&out).contains("both"), "Ctrl+Shift+V still pastes: {out:?}");
    // Ctrl+V "weft": a paste in a full-screen program too.
    h.app.model.settings.keys.insert("paste".into(), crate::app::KeyList::Keys(vec!["Ctrl+V".into(), "F5".into()]));
    h.app.rebuild_keys();
    let p = h.app.model.panes.get_mut(&id).unwrap();
    p.term.feed(&mut p.parser, b"\x1b[?1049h");
    h.frame_held(vec![Event::Paste("in vim".into())], Modifiers::CTRL);
    h.frames(1);
    let out = sent(&mut h);
    assert!(String::from_utf8_lossy(&out).contains("in vim") && !out.contains(&0x16), "Ctrl+V \"weft\" pastes in vim: {out:?}");
    // Taken off paste: Ctrl+Shift+V is the program's (^V).
    h.frame_held(vec![Event::Paste("not now".into())], Modifiers::CTRL | Modifiers::SHIFT);
    h.frames(1);
    let out = sent(&mut h);
    assert!(out.contains(&0x16) && !String::from_utf8_lossy(&out).contains("not now"), "no key of paste's now: ^V to the program: {out:?}");
    // F5 has no text: the clipboard is asked, and its text pasted.
    h.key(Key::F5, Modifiers::NONE);
    h.frames(1);
    assert!(h.app.model.panes[&id].paste_asked.is_some() && !sent(&mut h).windows(4).any(|w| w == b"\x1b[15"), "F5 asks the clipboard, is not sent");
    h.frame_held(vec![Event::Paste("from the clipboard".into())], Modifiers::NONE);
    h.frames(1);
    assert!(String::from_utf8_lossy(&sent(&mut h)).contains("from the clipboard"));
    // F5 with no text on the clipboard: said, not left waiting.
    h.frame(vec![Event::Key { key: Key::F5, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    h.app.model.panes.get_mut(&id).unwrap().paste_asked = Some(std::time::Instant::now() - std::time::Duration::from_secs(5));
    // A second gone by in one stalled frame is no "nothing": the answer's
    // frames come first.
    h.frames(1);
    assert!(h.app.model.panes[&id].paste_asked.is_some() && !h.app.win.toasts.iter().any(|t| t.text.starts_with("nothing to paste")), "not yet");
    h.frames(3);
    assert!(h.app.model.panes[&id].paste_asked.is_none() && h.app.win.toasts.iter().any(|t| t.text.starts_with("nothing to paste")), "nothing to paste, said");
    // ⌘X (a Mac's cut): no key a terminal has, nothing sent (^X left nano).
    h.frame_held(vec![Event::Cut], cmd);
    h.frames(1);
    assert!(sent(&mut h).is_empty(), "⌘X sends nothing");
    // Not in a terminal (no focus there): the key is weft's again.
    let p = h.app.model.panes.get_mut(&id).unwrap();
    p.term.feed(&mut p.parser, b"\x1b[?1049l");
    h.ctx.memory_mut(|m| m.surrender_focus(egui::Id::new(("pane", id))));
    h.key(Key::T, CTRL_SHIFT);
    h.frames(2);
    assert_eq!(h.app.win.tabs.len(), tabs + 1, "Ctrl+Shift+T outside a terminal: a new tab");
}

/// A program asking for the clipboard (OSC 52 "?") is asked of the user:
/// Enter gives it what is copied (the answer as OSC 52, ended as the ask
/// was), Esc an empty answer; no key reaches a terminal while it is asked.
/// Enter counts only after a moment in view with nothing typed (an Enter
/// meant for the shell, Shift+Enter, are no yes); a program refused is
/// refused again for a while, unasked; a clipboard that never comes is an
/// empty answer, and a paste of the user's own meanwhile stays theirs.
#[test]
fn a_clipboard_read_is_asked_first() {
    use crate::term::TermEvent;
    let mut h = Harness::new(json!({}));
    h.frames(3);
    let id = h.app.active_pane_id().unwrap();
    let sent = |h: &mut Harness| std::mem::take(&mut h.app.model.panes.get_mut(&id).unwrap().sent_log);
    let ask = |h: &mut Harness, bell: bool| h.app.handle_term_event(id, TermEvent::ClipboardRead { target: "c".into(), bell });
    // In view a moment with nothing typed, as if waited for.
    let seen = |h: &mut Harness| {
        if let Some(t) = h.app.win.clip_read.as_mut().and_then(|r| r.quiet.since.as_mut()) {
            *t -= std::time::Duration::from_secs(1);
        }
    };
    // An Enter as it comes up, typing meanwhile, Shift+Enter: no yes, and
    // nothing reaches the shell while it is asked.
    ask(&mut h, true);
    h.frames(2);
    assert!(h.shows("asks for this PC's clipboard"), "asked");
    sent(&mut h);
    h.key(Key::Enter, Modifiers::NONE);
    seen(&mut h);
    h.type_text("ls");
    h.key(Key::Enter, Modifiers::NONE);
    seen(&mut h);
    h.key(Key::Enter, Modifiers::SHIFT);
    h.frames(1);
    assert!(h.app.win.clip_read.is_some() && h.app.win.clip_reply.is_none(), "not given");
    assert!(sent(&mut h).is_empty(), "the keys were held back");
    // Allowed: the clipboard's text goes back.
    seen(&mut h);
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.app.win.clip_read.is_none() && h.app.win.clip_reply.is_some(), "allowed, the clipboard asked for");
    h.frame_held(vec![Event::Paste("secret".into())], Modifiers::NONE);
    let out = sent(&mut h);
    assert_eq!(out, b"\x1b]52;c;c2VjcmV0\x07", "only the answer: no Enter, no paste");
    // F5 asked for the clipboard at the same time: the one text comes
    // once, and both get it.
    ask(&mut h, true);
    h.frames(2);
    seen(&mut h);
    h.key(Key::Enter, Modifiers::NONE);
    h.app.model.panes.get_mut(&id).unwrap().paste_asked = Some(std::time::Instant::now());
    h.frame_held(vec![Event::Paste("shared".into())], Modifiers::NONE);
    h.frames(1);
    let out = String::from_utf8_lossy(&sent(&mut h)).into_owned();
    assert!(out.contains("\x1b]52;c;c2hhcmVk") && out.contains("shared") && h.app.model.panes[&id].paste_asked.is_none(), "both: {out:?}");
    assert!(h.app.win.clip_reply.is_none());
    // Allowed, but the clipboard is empty (no text comes): the user's own
    // paste meanwhile is a paste; the program gets nothing after a while.
    ask(&mut h, true);
    h.frames(2);
    seen(&mut h);
    h.key(Key::Enter, Modifiers::NONE);
    h.frame_held(vec![Event::Paste("my password".into())], Modifiers::CTRL | Modifiers::SHIFT);
    h.frames(1);
    let out = String::from_utf8_lossy(&sent(&mut h)).into_owned();
    assert!(out.contains("my password") && !out.contains("\x1b]52"), "pasted, not given: {out:?}");
    h.app.win.clip_reply.as_mut().unwrap().at -= std::time::Duration::from_secs(5);
    h.frames(1);
    assert_eq!(sent(&mut h), b"\x1b]52;c;\x07");
    assert!(h.app.win.clip_reply.is_none());
    // Refused: an empty answer, ended with ST as asked.
    ask(&mut h, false);
    h.frames(2);
    seen(&mut h);
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(1);
    assert_eq!(sent(&mut h), b"\x1b]52;c;\x1b\\", "nothing given, and no Esc to the program");
    assert!(!h.shows("asks for this PC's clipboard"));
    // Asked again soon after: refused unasked.
    ask(&mut h, true);
    assert!(h.app.win.clip_read.is_none() && sent(&mut h) == b"\x1b]52;c;\x07", "no question again");
    // Two at once: the second gets nothing at once.
    h.app.model.clip_refused = None;
    ask(&mut h, true);
    ask(&mut h, true);
    assert_eq!(sent(&mut h), b"\x1b]52;c;\x07");
    assert!(h.app.win.clip_read.is_some());
}

/// The editor keeps a few laid-out files, not every one ever opened.
#[test]
fn laid_out_files_are_not_kept_for_ever() {
    let mut h = Harness::new(json!({}));
    for n in 0..7 {
        let file = h.dir.join(format!("f{n}.rs"));
        std::fs::write(&file, format!("fn f{n}() {{}}\n")).unwrap();
        h.app.open_file("local", &file.display().to_string().replace('\\', "/"), 1);
        assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)), "opened");
        h.frames(3);
    }
    let kept = crate::ui_panels::kept_galleys(&h.ctx);
    assert!((1..=4).contains(&kept), "seven files were shown, {kept} layouts are kept");
}

/// weft with a terminal whose program is a python script: it prints what
/// `body` says (with `weft(...)` to send weft an event, as the shell
/// helpers do), then "ready-marker", then writes every line it is sent to
/// a file. What weft types into a terminal can be read back from it.
fn script_harness(body: &str, more: serde_json::Value) -> (Harness, std::path::PathBuf) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let stem = std::env::temp_dir().join(format!("weft-script-{}-{n}", std::process::id()));
    let (script, received) = (stem.with_extension("py"), stem.with_extension("txt"));
    let _ = std::fs::remove_file(&received);
    let head = "import base64, json, sys, time\nE = chr(27)\ndef weft(**m):\n    sys.stdout.write(E + ']7777;' + base64.b64encode(json.dumps(m).encode()).decode() + chr(7))\n    sys.stdout.flush()\n";
    let tail = format!("print('ready-marker', flush=True)\nout = open(r'{}', 'a', encoding='utf-8')\nwhile True:\n    line = sys.stdin.readline()\n    if not line:\n        break\n    out.write(line)\n    out.flush()\n    after(line)\n", received.display());
    let after = if body.contains("def after(") { "" } else { "def after(line):\n    pass\n" };
    std::fs::write(&script, format!("{head}{after}{body}\n{tail}")).unwrap();
    let prof = json!({"name": "t", "kind": "custom", "pty": [crate::testkit::py(), "-u", script.display().to_string()], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut settings = json!({"profiles": [prof]});
    for (k, v) in more.as_object().unwrap() {
        settings[k] = v.clone();
    }
    let mut h = Harness::new(settings);
    assert!(h.wait_for(30.0, |h| h.texts.iter().map(|t| t.0.as_str()).collect::<String>().contains("ready-marker")), "the script's output is on screen");
    // … and all of it: the line's end can come a moment after its text,
    // and moves every row up by one.
    let pane = h.app.active_pane_id().unwrap();
    let mut seen = (h.app.model.panes[&pane].term.generation, std::time::Instant::now());
    h.wait_for(10.0, |h| {
        let now = h.app.model.panes[&pane].term.generation;
        if now != seen.0 {
            seen = (now, std::time::Instant::now());
        }
        seen.1.elapsed().as_millis() > 400
    });
    (h, received)
}

fn received(file: &std::path::Path) -> String {
    std::fs::read_to_string(file).unwrap_or_default()
}

/// What a shell helper prints becomes a widget in the terminal: a table
/// (sorted by a click on a column), a progress bar (updated in place), a
/// choice (a click types its number), a file list (open, show in Files),
/// and a note pops up.
#[test]
fn shell_events_become_widgets() {
    use crate::app::WidgetKind;
    let body = r#"
def after(line):
    weft(t="widget", id="p1", kind="progress", rows=1, pct=100, label="done")
# (A pause after each, as when each is a command of its own; without one:
# widgets_printed_in_one_go_each_get_their_lines.)
weft(t="widget", id="t1", kind="table", rows=3, columns=["item", "count"], data=[["beta", "20"], ["alpha", "3"]])
print("item count"); print("beta 20"); print("alpha 3"); time.sleep(0.3)
weft(t="widget", id="p1", kind="progress", rows=1, pct=40, label="copying")
print("40% copying"); time.sleep(0.3)
weft(t="widget", id="c1", kind="choose", rows=3, options=["yes-please", "no-thanks"])
print("choose"); print("1) yes-please"); print("2) no-thanks"); time.sleep(0.3)
weft(t="widget", id="f1", kind="files", rows=3, dir="/d", entries=[
    {"name": "subdir", "path": "/d/subdir", "dir": True, "size": 0, "mtime": 0, "mode": "drwxr-xr-x"},
    {"name": "notes.txt", "path": "/d/notes.txt", "dir": False, "size": 2048, "mtime": 0, "mode": "-rw-r--r--"}])
print("Name"); print("subdir"); print("notes.txt"); time.sleep(0.3)
weft(t="notify", msg="hello from the shell")
"#;
    let (mut h, file) = script_harness(body, json!({}));
    let pane = h.app.active_pane_id().unwrap();
    let kinds = |h: &Harness| -> Vec<&'static str> {
        h.app.model.panes[&pane].widgets.iter().map(|w| match w.kind {
            WidgetKind::Table { .. } => "table",
            WidgetKind::Progress { .. } => "progress",
            WidgetKind::Choose { .. } => "choose",
            WidgetKind::Files { .. } => "files",
        }).collect()
    };
    assert_eq!(kinds(&h), ["table", "progress", "choose", "files"]);
    // Each where its own text was printed, one below the other.
    let lines: Vec<(u64, usize)> = h.app.model.panes[&pane].widgets.iter().map(|w| (w.anchor, w.rows)).collect();
    assert_eq!(lines, [(0, 3), (3, 1), (4, 3), (7, 3)], "the widgets' lines");
    assert!(h.app.win.toasts.iter().any(|t| t.text.contains("hello from the shell")), "the note pops up");
    assert!(h.shows("40%  copying"), "the progress bar says how far");
    // The table: a click on a column sorts by it.
    assert!(h.has("item") && h.has("count") && h.has("beta") && h.has("alpha"));
    let before = (h.at_exact("beta").y, h.at_exact("alpha").y);
    assert!(before.0 < before.1, "as printed: beta first");
    let col = h.at_exact("item");
    h.click(col);
    h.frames(2);
    assert!(h.app.model.panes[&pane].widgets[0].sort.is_some_and(|s| s.0 == 0), "sorted by the first column");
    assert!(h.at_exact("alpha").y < h.at_exact("beta").y, "alpha now comes first");
    // The choice: a click types its number, and the row is marked.
    let opt = h.at_exact("no-thanks");
    h.click(opt);
    assert_eq!(h.app.model.panes[&pane].widgets[2].chosen, Some(1), "clicked at {opt:?}; texts there: {:?}", h.texts.iter().filter(|(_, r)| r.expand(4.0).contains(opt)).map(|t| &t.0).collect::<Vec<_>>());
    assert!(h.wait_for(20.0, |_| received(&file).lines().any(|l| l.trim() == "2")), "the program was sent \"2\": {:?}", received(&file));
    assert!(h.shows("chosen"));
    // The file list: sizes are readable, a double click opens a file, the
    // menu shows a folder in Files.
    assert!(h.has("Name") && h.has("Size") && h.has("Mode") && h.has("2.0K") && h.has("drwxr-xr-x"));
    let row = h.at_exact("notes.txt");
    h.double_click(row);
    h.frames(2);
    assert!(h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.host == "t" && f.path == "/d/notes.txt"), "opened in the editor");
    let row = h.at_exact("subdir");
    h.right_click(row);
    h.click_text("Show in Files panel");
    assert_eq!(h.app.win.side.root, Some(("t".to_string(), "/d/subdir".to_string())));
    // The program answers by updating its progress bar: the same widget.
    assert!(h.wait_for(20.0, |h| h.shows("100%  done")), "updated in place");
    assert_eq!(kinds(&h).len(), 4, "not a fifth widget");
}

/// The composer's line and a paste reach the program in the terminal as
/// typed; a file's path is inserted at the prompt from Files.
#[test]
fn what_weft_types_reaches_the_program() {
    let (mut h, file) = script_harness("", json!({}));
    h.command("composer");
    h.type_text("echo composed");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |_| received(&file).contains("echo composed")), "the composer's line: {:?}", received(&file));
    // Typed straight into the terminal.
    h.click(egui::pos2(300.0, 500.0));
    h.type_text("typed here");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |_| received(&file).contains("typed here")), "typing: {:?}", received(&file));
    // Pasted (Ctrl+V arrives as a paste event).
    h.frame(vec![Event::Paste("pasted text".into())]);
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |_| received(&file).contains("pasted text")), "a paste: {:?}", received(&file));
}

/// The icon button with this tip on the row of the text `row`.
fn icon_on_row(h: &Harness, tip: &str, row: &str) -> egui::Pos2 {
    let y = h.at(row).y;
    h.icons.iter().find(|(t, r)| t.contains(tip) && (r.center().y - y).abs() < 12.0).unwrap_or_else(|| panic!("no \"{tip}\" on the row of \"{row}\"")).1.center()
}

/// Keyboard shortcuts: + takes the next key pressed as a key of that
/// command (Esc: none after all), the key then runs it, ↺ and Reset all
/// go back to the defaults.
#[test]
fn a_key_is_bound_by_pressing_it() {
    const CTRL_ALT: Modifiers = Modifiers { alt: true, ctrl: true, shift: false, mac_cmd: false, command: true };
    let mut h = Harness::new(json!({}));
    h.command("keys");
    h.frames(2);
    let row = "New tab (same host)";
    // + then Esc: nothing bound, and the window stays.
    let plus = icon_on_row(&h, "add a key", row);
    h.click(plus);
    assert_eq!(h.app.win.keys_window.as_ref().and_then(|w| w.capture), Some("new_tab"));
    assert!(h.shows("press keys"), "the row says it is waiting");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.keys_window.as_ref().is_some_and(|w| w.capture.is_none()), "Esc ends the waiting, not the window");
    assert!(!h.app.model.settings.keys.contains_key("new_tab"));
    // + then Ctrl+Alt+K: bound beside the default; nothing reached the terminal.
    let plus = icon_on_row(&h, "add a key", row);
    h.click(plus);
    h.key(Key::K, CTRL_ALT);
    assert_eq!(h.app.model.settings.keys.get("new_tab"), Some(&crate::app::KeyList::Keys(vec!["Ctrl+Shift+T".to_string(), "Ctrl+Alt+K".to_string()])));
    assert!(h.shows("changed (1)"));
    assert_eq!(h.app.win.tabs.len(), 1, "binding it did not run it");
    // The filter: only the changed ones.
    h.click_text("changed (1)");
    assert!(h.shows(row) && !h.shows("Split right"), "only the changed command is listed");
    h.click_text("changed (1)");
    // The search field finds commands by key.
    h.click_text("search commands or keys");
    h.type_text("ctrl+alt+k");
    assert!(h.shows(row) && !h.shows("Split right"), "found by its key");
    h.key(Key::A, Modifiers::COMMAND);
    h.key(Key::Backspace, Modifiers::NONE);
    // The new key works once the window is closed.
    h.key(Key::Escape, Modifiers::NONE);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.keys_window.is_none(), "Esc closes the window");
    h.key(Key::K, CTRL_ALT);
    assert_eq!(h.app.win.tabs.len(), 2, "Ctrl+Alt+K opens a tab");
    // ↺: back to the default; the key no longer does it.
    h.command("keys");
    h.frames(2);
    let back = icon_on_row(&h, "back to the default", row);
    h.click(back);
    assert!(!h.app.model.settings.keys.contains_key("new_tab"));
    h.key(Key::Escape, Modifiers::NONE);
    h.key(Key::K, CTRL_ALT);
    assert_eq!(h.app.win.tabs.len(), 2, "the key is no longer bound");
    // A key two commands share is counted as a clash; Reset all clears it.
    h.command("keys");
    h.frames(2);
    let plus = icon_on_row(&h, "add a key", row);
    h.click(plus);
    h.key(Key::D, CTRL_SHIFT);
    assert!(h.shows("clashes (2)"), "New tab and Split right share Ctrl+Shift+D");
    h.click_text("Reset all");
    assert!(h.app.model.settings.keys.is_empty());
    assert!(h.shows("clashes (0)") && h.shows("changed (0)"));
}

fn tab_hosts(h: &Harness) -> Vec<String> {
    h.app.win.tabs.iter().map(|t| h.app.model.panes[&t.active].host.clone()).collect()
}

/// Where the tab with this title is (the status bar names the host too).
fn tab_at(h: &Harness, title: &str) -> egui::Pos2 {
    h.texts.iter().find(|(t, r)| t == title && r.top() < 40.0).unwrap_or_else(|| panic!("no tab \"{title}\"")).1.center()
}

/// The tab bar: a click switches, a drag moves the tab, + opens one, a
/// tab's × and a middle click close it, the menu closes the others.
#[test]
fn the_tab_bar_switches_moves_and_closes() {
    let mut profiles = Vec::new();
    let mut session = Vec::new();
    for name in ["aa", "bb", "cc"] {
        profiles.push(crate::testkit::idle_profile(name));
        session.push(json!({"t": "Pane", "host": name, "cwd": null}));
    }
    let mut h = Harness::new(json!({"profiles": profiles, "session": session, "confirm_running": false}));
    assert_eq!(tab_hosts(&h), ["aa", "bb", "cc"]);
    // A click switches.
    let b = tab_at(&h, "bb");
    h.click(b);
    assert_eq!(h.app.win.active_tab, 1);
    // A drag past the last tab moves it there; it stays the active one.
    let (a, c) = (tab_at(&h, "aa"), tab_at(&h, "cc"));
    h.drag(a, c + egui::vec2(70.0, 0.0));
    assert_eq!(tab_hosts(&h), ["bb", "cc", "aa"]);
    assert_eq!(h.app.win.active_tab, 2, "the dragged tab is the active one");
    // … and back in front of the first.
    let (a, b) = (tab_at(&h, "aa"), tab_at(&h, "bb"));
    h.drag(a, b - egui::vec2(30.0, 0.0));
    assert_eq!(tab_hosts(&h), ["aa", "bb", "cc"]);
    // + opens a tab on the active tab's host, and shows it.
    h.click_icon("new tab on the same host");
    assert_eq!(tab_hosts(&h), ["aa", "bb", "cc", "aa"]);
    assert_eq!(h.app.win.active_tab, 3);
    // The active tab's ×.
    let last = h.texts.iter().filter(|(t, r)| t == "aa" && r.top() < 40.0).map(|(_, r)| *r).fold(None, |m: Option<egui::Rect>, r| Some(m.map_or(r, |m| if r.left() > m.left() { r } else { m }))).unwrap();
    h.click(egui::pos2(last.left() - 22.0 + 110.0 - 15.0, last.center().y));
    assert_eq!(tab_hosts(&h), ["aa", "bb", "cc"], "the × closed it");
    // A middle click closes a tab that is not the active one.
    let b = tab_at(&h, "bb");
    let active_before = h.app.model.panes[&h.app.win.tabs[h.app.win.active_tab].active].host.clone();
    h.frame(vec![Event::PointerMoved(b)]);
    h.frame(vec![Event::PointerButton { pos: b, button: egui::PointerButton::Middle, pressed: true, modifiers: Modifiers::NONE }]);
    h.frame(vec![Event::PointerButton { pos: b, button: egui::PointerButton::Middle, pressed: false, modifiers: Modifiers::NONE }]);
    h.frames(2);
    assert_eq!(tab_hosts(&h), ["aa", "cc"]);
    assert_eq!(h.app.model.panes[&h.app.win.tabs[h.app.win.active_tab].active].host, active_before, "the active tab is still the same one");
    // The menu: with two tabs, "Close to the left" of the first has nothing to close.
    h.command("new_tab");
    let n = h.app.win.tabs.len();
    let c = tab_at(&h, "cc");
    h.right_click(c);
    assert!(h.shows("Close others") && h.shows("Close to the right") && h.shows("Close to the left") && h.shows("Close all"));
    h.click_text("Close others");
    h.frames(2);
    assert_eq!(tab_hosts(&h), ["cc"], "of {n} tabs only the clicked one is left");
}

/// The window's buttons, at the start of the status bar (they were in the
/// terminal's tab bar, which can be anywhere), and the tab bar's split
/// buttons do what their tips say.
#[test]
fn the_window_buttons() {
    let mut h = Harness::new(json!({}));
    assert!(!h.app.win.editor.visible && !h.app.win.state.sidebar);
    // ☰, the side panel's, the editor's … the theme's, in the status bar.
    let (menu, side, ed, theme) = (h.at_exact("\u{2630}"), h.icon("side panel ("), h.icon("editor ("), h.icon("theme"));
    assert!(menu.x < side.x && side.x < ed.x && ed.x < theme.x, "{menu:?} {side:?} {ed:?} {theme:?}");
    let bottom = h.size.y - 24.0;
    assert!([menu, side, ed, theme].iter().all(|p| p.y > bottom), "in the status bar");
    h.click_icon("editor (");
    assert!(h.app.win.editor.visible);
    h.click_icon("editor (");
    assert!(!h.app.win.editor.visible);
    h.click_icon("side panel (");
    assert!(h.app.win.state.sidebar);
    h.click_icon("side panel (");
    assert!(!h.app.win.state.sidebar);
    h.click_icon("split right");
    assert_eq!(h.app.model.panes.len(), 2);
    h.click_icon("split down");
    assert_eq!(h.app.model.panes.len(), 3);
    h.click_icon("command palette");
    assert!(h.app.win.palette.is_some());
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.palette.is_none());
    let help = h.at_exact("?");
    h.click(help);
    assert!(h.app.win.help.is_some());
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.help.is_none());
    let fonts = h.at_exact("Aa");
    h.click(fonts);
    assert!(h.app.win.font_menu.is_some());
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.font_menu.is_none());
    h.click_icon("theme");
    assert!(h.app.win.theme_menu.is_some());
    // (Above its button, on the screen.)
    h.frames(1);
    let catppuccin = h.find("Catppuccin Mocha").expect("the theme menu");
    assert!(catppuccin.bottom() < bottom && catppuccin.top() > 0.0, "{catppuccin:?}");
    h.click_icon("theme");
    assert!(h.app.win.theme_menu.is_none());
    // The ☰ menu lists every command with its keys; a click runs it.
    h.click(menu);
    assert!(h.shows("New tab (same host)") && h.shows("Ctrl+Shift+T"), "commands and their keys");
    let first = h.find("New tab (same host)").unwrap();
    assert!(first.top() > 0.0 && first.bottom() < bottom, "above its button: {first:?}");
    // (Further down the list, with fonts a little taller, it is scrolled to.)
    for _ in 0..30 {
        if h.seen_texts().iter().any(|(t, r)| t == "Zoom / restore pane" && r.bottom() < bottom) {
            break;
        }
        h.wheel(first.center(), -3.0, Modifiers::NONE);
    }
    // (Where it is once the scrolling, which glides, has come to rest.)
    h.frames(20);
    let zoom = h.seen_texts().into_iter().find(|(t, r)| t == "Zoom / restore pane" && r.bottom() < bottom).expect("Zoom in the menu").1;
    h.click(zoom.center());
    h.frames(2);
    assert!(h.app.win.tabs[0].zoomed, "the menu ran the command");
    assert!(!h.shows("New tab (same host)"), "and closed");
}

/// Commands that change a setting or the layout, one by one.
#[test]
fn commands_do_what_they_say() {
    use crate::app::CursorStyle;
    let mut h = Harness::new(json!({"sidebar": true}));
    let toast = |h: &Harness, text: &str| h.app.win.toasts.iter().any(|t| t.text.contains(text));
    // Focus mode hides the side panel and the editor, and brings them back.
    h.command("editor");
    assert!(h.app.win.editor.visible && h.app.win.state.sidebar);
    h.command("focus_mode");
    assert!(!h.app.win.editor.visible && !h.app.win.state.sidebar);
    h.command("focus_mode");
    assert!(h.app.win.editor.visible && h.app.win.state.sidebar, "as they were");
    h.command("editor");
    // The cursor goes round its three shapes.
    assert_eq!(h.app.model.settings.cursor_style, CursorStyle::Block);
    h.command("cursor_style");
    assert_eq!(h.app.model.settings.cursor_style, CursorStyle::Bar);
    assert!(toast(&h, "cursor: bar"));
    h.command("cursor_style");
    assert_eq!(h.app.model.settings.cursor_style, CursorStyle::Underline);
    h.command("cursor_style");
    assert_eq!(h.app.model.settings.cursor_style, CursorStyle::Block);
    // Font and UI size: a step each way, the default, and their ends.
    let size = h.app.model.settings.font_size;
    h.command("font_bigger");
    assert_eq!(h.app.model.settings.font_size, size + 1.0);
    h.command("font_smaller");
    h.command("font_smaller");
    assert_eq!(h.app.model.settings.font_size, size - 1.0);
    for _ in 0..40 {
        h.app.run_command_id("font_smaller");
    }
    assert_eq!(h.app.model.settings.font_size, 8.0, "no smaller than 8");
    for _ in 0..40 {
        h.app.run_command_id("font_bigger");
    }
    assert_eq!(h.app.model.settings.font_size, 32.0, "no bigger than 32");
    h.command("font_default");
    assert_eq!(h.app.model.settings.font_size, 14.0);
    h.command("ui_bigger");
    assert_eq!(h.app.model.settings.ui_scale, 1.1);
    h.command("ui_smaller");
    h.command("ui_smaller");
    assert_eq!(h.app.model.settings.ui_scale, 0.9);
    for _ in 0..40 {
        h.app.run_command_id("ui_smaller");
    }
    assert_eq!(h.app.model.settings.ui_scale, 0.6);
    for _ in 0..40 {
        h.app.run_command_id("ui_bigger");
    }
    assert_eq!(h.app.model.settings.ui_scale, 2.5);
    h.command("ui_default");
    assert_eq!(h.app.model.settings.ui_scale, 1.0);
    // Switches.
    let hidden = h.app.model.settings.show_hidden;
    h.command("hidden_files");
    assert_eq!(h.app.model.settings.show_hidden, !hidden);
    let breaks = h.app.model.settings.markdown_breaks;
    h.command("markdown_breaks");
    assert_eq!(h.app.model.settings.markdown_breaks, !breaks);
    assert!(toast(&h, "Markdown:"));
    h.command("theme_system");
    assert_eq!(h.app.model.settings.theme, "system");
    h.command("shell_cmd");
    assert_eq!(h.app.model.settings.local_shell, crate::host::LocalShell::Cmd);
    assert!(toast(&h, "local shell: "));
    // Zoom needs a split; then it shows one pane, and both again.
    h.command("zoom");
    assert!(toast(&h, "zoom needs a split tab"));
    assert!(!h.app.win.tabs[0].zoomed);
    h.command("split_right");
    let (left, right) = {
        let mut ids: Vec<usize> = h.app.model.panes.keys().copied().collect();
        ids.sort();
        (ids[0], ids[1])
    };
    assert_eq!(h.app.active_pane_id(), Some(right), "the new pane has the keyboard");
    h.command("zoom");
    assert!(h.app.win.tabs[0].zoomed);
    h.command("zoom");
    assert!(!h.app.win.tabs[0].zoomed);
    // Focus moves between the panes of a split.
    h.command("focus_left");
    assert_eq!(h.app.active_pane_id(), Some(left));
    h.command("focus_left");
    assert_eq!(h.app.active_pane_id(), Some(left), "nothing further left");
    h.command("focus_right");
    assert_eq!(h.app.active_pane_id(), Some(right));
    h.command("split_down");
    let below = h.app.active_pane_id().unwrap();
    h.command("focus_up");
    assert_eq!(h.app.active_pane_id(), Some(right));
    h.command("focus_down");
    assert_eq!(h.app.active_pane_id(), Some(below));
    // Memos shows the memo folder in Files; History its tab; Privacy, Help,
    // Features and the pickers their windows.
    h.command("history");
    assert!(h.app.win.side.tab == crate::app::SideTab::History);
    h.command("memos");
    assert!(h.app.win.side.tab == crate::app::SideTab::Files);
    assert!(h.app.win.side.root.as_ref().is_some_and(|(host, dir)| host == "local" && dir.contains("memo")), "{:?}", h.app.win.side.root);
    h.command("privacy");
    assert!(h.app.model.records_window.is_some());
    h.key(Key::Escape, Modifiers::NONE);
    h.command("features");
    assert!(h.app.win.help.as_ref().is_some_and(|w| w.features));
    h.key(Key::Escape, Modifiers::NONE);
    h.command("open_memo");
    assert!(h.app.win.memo_picker);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(!h.app.win.memo_picker);
    h.command("theme");
    assert!(h.app.win.theme_menu.is_some());
    h.command("fonts");
    assert!(h.app.win.font_menu.is_some());
    // settings.json opens in the editor, as it is on disk.
    h.command("settings_file");
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.path.ends_with("settings.json") && !f.loading)), "settings.json is open");
    assert!(h.app.win.editor.visible);
}

/// A terminal with two commands run in it as a shell with marks would show
/// them (`echo hi`, then `seq` with a hundred lines of output), a few lines
/// before them and a path after.
fn shell_harness() -> (Harness, std::path::PathBuf) {
    shell_harness_in(json!({}))
}

/// … with these settings besides.
fn shell_harness_in(more: serde_json::Value) -> (Harness, std::path::PathBuf) {
    // (A pause after each mark: Windows' pseudo console hands a mark on at
    // once and the text when it next draws.)
    let body = r#"
def mark(s):
    sys.stdout.write(E + ']133;' + s + chr(7))
    sys.stdout.flush()
    time.sleep(0.25)
def say(s):
    sys.stdout.write(s)
    sys.stdout.flush()
    time.sleep(0.25)
say('motd-1\r\nmotd-2\r\nmotd-3\r\n')
mark('A'); say('$ '); mark('B'); say('echo hi\r\n'); mark('C'); say('hi\r\nthere\r\n'); mark('D;0')
mark('A'); say('$ '); mark('B'); say('seq\r\n'); mark('C')
say(''.join('line-%02d word-%02d\r\n' % (i, i) for i in range(100)))
mark('D;3')
say('see /proj/src/main.rs:12:3 for it\r\n')
mark('A'); say('$ '); mark('B')
"#;
    script_harness(body, more)
}

/// The middle of the character cell where `needle` starts, in the terminal
/// row that shows it.
fn cell(h: &Harness, needle: &str) -> egui::Pos2 {
    let (text, rect) = h.texts.iter().find(|(t, _)| t.contains(needle)).unwrap_or_else(|| panic!("\"{needle}\" is not on screen"));
    let at = text[..text.find(needle).unwrap()].chars().count();
    let cw = rect.width() / text.chars().count() as f32;
    egui::pos2(rect.left() + (at as f32 + 0.5) * cw, rect.center().y)
}

/// The terminal's "Copy selection": what is selected, as text (from its
/// menu: a right click opens it when set so).
fn copy_selection(h: &mut Harness, at: egui::Pos2) -> String {
    h.copied = None;
    h.app.model.settings.right_click = crate::app::RightClick::Menu;
    h.right_click(at);
    h.click_text("Copy selection");
    h.frames(2);
    h.copied.clone().unwrap_or_default()
}

/// A character weft's own fonts lack (kana, hanzi, Thai, …) printed in a
/// terminal, and in a file name: drawn with a font the system has
/// installed, found for it, not a box.
#[test]
fn a_character_weft_lacks_is_drawn_with_an_installed_font() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx, crate::theme::DEFAULT_FONT, crate::theme::DEFAULT_ICON_FONT);
    let _ = ctx.run(Default::default(), |_| {});
    let font = crate::theme::term_font(14.0);
    // One weft lacks and an installed font has (none such here: nothing to
    // find).
    let lacking: Vec<char> = ctx.fonts(|f| ['あ', '中', 'ก', 'ע', 'ب', 'ሀ', 'ᚠ'].into_iter().filter(|c| !f.has_glyph(&font, *c)).collect());
    let Some(c) = lacking.into_iter().find(|c| weft_draw::fallback::system_has(*c)) else { return };
    let body = format!("print('shown: {c}{c}', flush=True)\n");
    let (mut h, _file) = script_harness(&body, json!({}));
    let lacks = |h: &Harness| !h.ctx.fonts(|f| f.has_glyph(&crate::theme::term_font(h.app.model.settings.font_size), c));
    assert!(h.wait_for(30.0, |h| h.shows("shown:")), "printed");
    // Drawn after a few frames (looked for on a thread of its own).
    assert!(h.wait_for(60.0, |h| !lacks(h)), "{c:?} drawn with an installed font");
    assert!(h.ctx.fonts(|f| f.has_glyph(&egui::FontId::proportional(13.0), c)), "the UI's text has it too (a file name)");
}

/// Several rows picked in Files: Shift+click a range, Ctrl+click one more
/// or one less, a box dragged up from the space below the rows, Ctrl+A,
/// Esc; their menu copies their paths and deletes them all after one
/// question; a drag of one of them takes them all.
#[test]
fn several_files_are_picked_together() {
    let dir = std::env::temp_dir().join(format!("weft-pick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for n in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        std::fs::write(dir.join(n), "x").unwrap();
    }
    let root = dir.display().to_string().replace('\\', "/");
    let p = |n: &str| format!("{root}/{n}");
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    assert!(h.wait_for(10.0, |h| h.has("d.txt")), "listed");
    let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    let shift = Modifiers { shift: true, ..Modifiers::NONE };
    // A, then Shift+click C: A to C.
    h.click(h.at_exact("a.txt"));
    h.click_with(h.at_exact("c.txt"), shift);
    assert_eq!(h.app.win.side.picked, [p("a.txt"), p("b.txt"), p("c.txt")]);
    // Ctrl+click B: one less; D: one more.
    h.click_with(h.at_exact("b.txt"), ctrl);
    h.click_with(h.at_exact("d.txt"), ctrl);
    assert_eq!(h.app.win.side.picked, [p("a.txt"), p("c.txt"), p("d.txt")]);
    // Their menu: their paths, one a line.
    h.right_click(h.at_exact("a.txt"));
    assert!(h.shows("3 picked"), "the menu for them all");
    h.copied = None;
    h.click_text("Copy paths");
    h.frames(2);
    assert_eq!(h.copied.as_deref(), Some([p("a.txt"), p("c.txt"), p("d.txt")].join("\n").as_str()));
    // A plain click: one again; Esc: none; Ctrl+A over the panel: all.
    h.click(h.at_exact("b.txt"));
    assert!(h.app.win.side.picked.is_empty() && h.app.win.side.selected.as_deref() == Some(p("b.txt").as_str()));
    h.hover(h.at_exact("b.txt"));
    h.key(Key::A, ctrl);
    assert_eq!(h.app.win.side.picked.len(), 4, "Ctrl+A: every row");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.side.picked.is_empty(), "Esc: none");
    // A box from the space below the rows up over C and D.
    let d = h.at_exact("d.txt");
    let c = h.at_exact("c.txt");
    h.drag(egui::pos2(d.x + 40.0, d.y + 60.0), egui::pos2(c.x + 40.0, c.y));
    assert_eq!(h.app.win.side.picked, [p("c.txt"), p("d.txt")], "the rows the box crossed, in their order");
    assert!(h.app.win.side.band.is_none(), "the box ended");
    // A box let go out of the window ends too (nothing picked later by it).
    let below = egui::pos2(d.x + 40.0, d.y + 60.0);
    h.frame(vec![egui::Event::PointerMoved(below)]);
    h.held = ctrl;
    h.frame(vec![egui::Event::PointerButton { pos: below, button: egui::PointerButton::Primary, pressed: true, modifiers: ctrl }]);
    for k in 1..4 {
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(below.x, below.y + 10.0 * k as f32))]);
    }
    h.frame(vec![egui::Event::PointerGone]);
    h.frame(vec![egui::Event::PointerButton { pos: below, button: egui::PointerButton::Primary, pressed: false, modifiers: ctrl }]);
    h.held = Modifiers::NONE;
    h.frames(2);
    assert!(h.app.win.side.band.is_none(), "let go outside: the box ended");
    h.hover(h.at_exact("a.txt"));
    h.frames(2);
    assert_eq!(h.app.win.side.picked, [p("c.txt"), p("d.txt")], "and picked nothing more");
    // A drag of one of them takes them both.
    let c = h.at_exact("c.txt");
    h.frame(vec![egui::Event::PointerMoved(c)]);
    h.frame(vec![egui::Event::PointerButton { pos: c, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    for k in 1..6 {
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(c.x + 8.0 * k as f32, c.y + 3.0 * k as f32))]);
    }
    assert_eq!(h.app.win.file_drag.as_ref().map(|d| d.1.clone()), Some(vec![p("c.txt"), p("d.txt")]), "both dragged");
    let at = egui::pos2(c.x + 40.0, c.y + 15.0);
    h.frame(vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    h.frames(2);
    assert!(h.app.win.file_drag.is_none(), "let go");
    // Delete them both: asked once, both go.
    h.right_click(h.at_exact("c.txt"));
    h.click_text("Delete 2…");
    h.frames(2);
    assert!(h.shows("2 items"), "asked once for both");
    h.click_text("Delete for good");
    assert!(h.wait_for(10.0, |_| !dir.join("c.txt").exists() && !dir.join("d.txt").exists()), "both gone");
    assert!(dir.join("a.txt").exists() && dir.join("b.txt").exists(), "the others stay");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Rows dragged out of the window (the pointer past its edge, the button
/// still held) go to the system's drag: a browser's upload, a file
/// manager. Files on this PC go as they are.
#[test]
fn files_dragged_out_of_the_window() {
    let dir = std::env::temp_dir().join(format!("weft-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for n in ["a.txt", "b.txt"] {
        std::fs::write(dir.join(n), "x").unwrap();
    }
    let root = dir.display().to_string().replace('\\', "/");
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    assert!(h.wait_for(10.0, |h| h.has("b.txt")), "listed");
    h.click(h.at_exact("a.txt"));
    h.click_with(h.at_exact("b.txt"), Modifiers { shift: true, ..Modifiers::NONE });
    let a = h.at_exact("a.txt");
    h.frame(vec![egui::Event::PointerMoved(a)]);
    h.frame(vec![egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    for k in 1..4 {
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(a.x + 10.0 * k as f32, a.y))]);
    }
    assert!(h.app.win.file_drag.is_some(), "dragging");
    // Past the window's left edge, still held.
    h.frame(vec![egui::Event::PointerMoved(egui::pos2(-30.0, a.y))]);
    let want: Vec<std::path::PathBuf> = ["a.txt", "b.txt"].iter().map(|n| std::path::PathBuf::from(format!("{root}/{n}"))).collect();
    assert_eq!(h.app.model.drag.out.as_ref(), Some(&want), "both handed to the system's drag");
    assert!(h.app.win.file_drag.is_none(), "weft's own drag ended");
    // The pointer gone from the window (as some systems say it) does the same.
    h.app.model.drag.out = None;
    h.frame(vec![egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    h.frame(vec![egui::Event::PointerMoved(a)]);
    h.frame(vec![egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    for k in 1..4 {
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(a.x + 10.0 * k as f32, a.y))]);
    }
    h.frame(vec![egui::Event::PointerGone]);
    assert_eq!(h.app.model.drag.out.as_ref(), Some(&want), "gone from the window: out");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A tooltip comes once the pointer rests on a thing (0.8 s), and on the
/// next thing only after resting there too: passing over Files' rows
/// showed one at once, and after the first, every row's came at once.
#[test]
fn a_tooltip_waits_for_the_pointer_to_rest() {
    let dir = std::env::temp_dir().join(format!("weft-tips-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for n in ["first.txt", "second.txt"] {
        std::fs::write(dir.join(n), "x").unwrap();
    }
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    // The style weft starts with (main applies it).
    crate::theme::apply(&h.ctx, crate::theme::active());
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &dir.display().to_string().replace('\\', "/"));
    assert!(h.wait_for(10.0, |h| h.has("first.txt") && h.has("second.txt")), "listed");
    let tip = "double-click: open in editor";
    let (a, b) = (h.at_exact("first.txt"), h.at_exact("second.txt"));
    // A frame is a 60th of a second. (The pointer comes from elsewhere,
    // as a hand's does: one never moved is "still" for ever.)
    h.hover(egui::pos2(a.x + 300.0, a.y + 300.0));
    h.frames(5);
    h.hover(a);
    h.frames(30);
    assert!(!h.shows(tip), "not at half a second");
    h.frames(40);
    assert!(h.shows(tip), "after resting there");
    // On to the next row: it waits again.
    h.hover(b);
    h.frames(10);
    assert!(!h.shows(tip), "not at once on the next row");
    h.frames(60);
    assert!(h.shows(tip), "after resting there too");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The mouse in a terminal: the wheel scrolls back, a drag selects
/// characters, a double click a word, a triple click a line, Alt+drag a
/// block of columns; a click drops the selection; Ctrl+click opens a path.
#[test]
fn the_mouse_in_a_terminal() {
    const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };
    let (mut h, _file) = shell_harness();
    let pane = h.app.active_pane_id().unwrap();
    let scroll = |h: &Harness| h.app.model.panes[&pane].scroll;
    // The wheel: back into what scrolled off, and down again to the end.
    let mid = egui::pos2(400.0, 400.0);
    assert_eq!(scroll(&h), 0);
    assert!(!h.shows("line-00"), "the first lines have scrolled off");
    h.wheel(mid, 3.0, Modifiers::NONE);
    let up = scroll(&h);
    assert!(up > 0, "scrolled back");
    h.wheel(mid, 3.0, Modifiers::NONE);
    assert!(scroll(&h) > up, "and further");
    h.wheel(mid, -1000.0, Modifiers::NONE);
    assert_eq!(scroll(&h), 0, "down stops at the end");
    assert!(h.shows("line-99"));
    // A double click: the word.
    let w = cell(&h, "word-98");
    h.clicks(w, 2);
    assert!(h.app.model.panes[&pane].sel.is_some(), "the word stays selected");
    assert_eq!(copy_selection(&mut h, w), "word-98");
    // A triple click: the line.
    let l = cell(&h, "line-97");
    h.clicks(l, 3);
    assert_eq!(copy_selection(&mut h, l), "line-97 word-97");
    // A drag: the characters from where it began to where it ended.
    let (a, b) = (cell(&h, "line-96"), cell(&h, "word-96"));
    h.drag(a, b);
    assert_eq!(copy_selection(&mut h, a), "line-96 w");
    // Over two lines: the rest of the first and the start of the second.
    let (a, b) = (cell(&h, "word-95"), cell(&h, "line-96"));
    h.drag(a, b + egui::vec2((b.x - cell(&h, "ine-96").x).abs() * 3.0, 0.0));
    assert_eq!(copy_selection(&mut h, a), "word-95\nline");
    // Alt+drag: a block of columns.
    let (a, b) = (cell(&h, "line-94"), cell(&h, "ne-96"));
    h.held = Modifiers::ALT;
    h.drag(a, b);
    h.held = Modifiers::NONE;
    assert_eq!(copy_selection(&mut h, a), "lin\nlin\nlin");
    // A plain click drops the selection.
    h.click(mid);
    assert!(h.app.model.panes[&pane].sel.is_none());
    // Ctrl+click on a path with a line number opens it there.
    let path = cell(&h, "/proj/src/main.rs");
    h.click_with(path + egui::vec2(20.0, 0.0), CTRL);
    h.frames(2);
    assert!(h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.host == "t" && f.path == "/proj/src/main.rs"), "opened: {:?}", h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).map(|f| &f.path).collect::<Vec<_>>());
    // A plain word is not a path: a Ctrl+click on it opens nothing.
    let n = h.app.win.editor.tabs.len();
    let word = cell(&h, "see ");
    h.click_with(word, CTRL);
    h.frames(2);
    assert_eq!(h.app.win.editor.tabs.len(), n);
    // The terminal's menu splits and closes panes.
    h.command("editor");
    h.right_click(mid);
    h.click_text("Split right");
    h.frames(2);
    assert_eq!(h.app.model.panes.len(), 2);
}

/// A command and its output are a block: its buttons copy the command or
/// the output, fold it, run it again, put it in the composer, open the
/// output in the editor; commands fold them all and jump between them.
#[test]
fn a_command_block_has_its_buttons() {
    use crate::term::BlockState;
    let (mut h, file) = shell_harness();
    let pane = h.app.active_pane_id().unwrap();
    {
        let blocks = &h.app.model.panes[&pane].term.blocks;
        let done: Vec<(&str, Option<i32>)> = blocks.iter().filter(|b| b.state() == BlockState::Done).map(|b| (b.command.as_str(), b.exit)).collect();
        assert_eq!(done, [("echo hi", Some(0)), ("seq", Some(3))], "two commands, with how they ended");
    }
    // The first one has scrolled off: "previous command" goes to it.
    assert!(!h.shows("echo hi"));
    h.command("prev_command");
    h.command("prev_command");
    assert!(h.shows("echo hi"), "back at the first command");
    assert!(h.app.model.panes[&pane].scroll > 0);
    // Its buttons show when the pointer is on it.
    let on = cell(&h, "echo hi");
    h.hover(on);
    h.click_icon("copy command");
    assert_eq!(h.copied.as_deref(), Some("echo hi"));
    h.click_icon("copy output");
    assert_eq!(h.copied.as_deref().map(|s| s.trim_end()), Some("hi\nthere"));
    // Folding and unfolding: the command stays where it is on screen
    // (scrolled back, it used to slide away from under the pointer).
    h.click_icon("fold output");
    assert!(h.app.model.panes[&pane].term.blocks[0].folded);
    assert!(!h.texts.iter().any(|(t, _)| t.trim_end() == "there"), "the output is folded away");
    assert_eq!(cell(&h, "echo hi"), on, "folded: the command has not moved");
    h.hover(on);
    h.click_icon("unfold output");
    assert!(!h.app.model.panes[&pane].term.blocks[0].folded);
    assert!(h.texts.iter().any(|(t, _)| t.trim_end() == "there"));
    assert_eq!(cell(&h, "echo hi"), on, "unfolded: nor now");
    h.hover(on);
    h.click_icon("edit in composer");
    assert_eq!(h.app.model.panes[&pane].composer.as_ref().map(|c| c.text.as_str()), Some("echo hi"));
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.model.panes[&pane].composer.is_none());
    // (The composer is at the prompt: the terminal went back to its end.)
    h.command("prev_command");
    h.command("prev_command");
    h.hover(cell(&h, "echo hi"));
    h.click_icon("run again");
    assert!(h.wait_for(20.0, |_| received(&file).contains("echo hi")), "run again types the command: {:?}", received(&file));
    // Fold all, unfold all.
    h.command("fold_all");
    assert!(h.app.model.panes[&pane].term.blocks.iter().filter(|b| b.state() == BlockState::Done).all(|b| b.folded));
    assert!(!h.shows("line-50"));
    h.command("unfold_all");
    assert!(h.app.model.panes[&pane].term.blocks.iter().all(|b| !b.folded));
    // Next command: on to the second, then to the end.
    h.command("prev_command");
    h.command("prev_command");
    let at_first = h.app.model.panes[&pane].scroll;
    h.command("next_command");
    assert!(h.app.model.panes[&pane].scroll < at_first, "the second command is further down");
    h.command("next_command");
    assert_eq!(h.app.model.panes[&pane].scroll, 0, "past the last: the end");
    // The output in the editor, as a file of its own (last: the editor
    // takes room from the terminal, and the shell draws its screen again).
    h.command("prev_command");
    h.command("prev_command");
    h.hover(cell(&h, "echo hi"));
    h.click_icon("open output in editor");
    assert!(h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.scratch && f.path == "output: echo hi" && f.text.trim_end() == "hi\nthere"), "the output as a scratch file");
    // Clear scrollback: what scrolled off is gone.
    h.command("clear_scrollback");
    h.wheel(egui::pos2(400.0, 400.0), 50.0, Modifiers::NONE);
    assert!(!h.shows("motd-1") && !h.shows("line-00"), "nothing to scroll back to");
    assert_eq!(h.app.model.panes[&pane].scroll, 0);
}

/// Find in scrollback, as VS Code's and iTerm's: the newest hit (the
/// bottom one) shown as it is typed, Enter goes up to older ones and
/// Shift+Enter down (Enter went to the oldest first), both arrows; Aa is
/// case, × closes. Opened with a word selected, that word is looked for;
/// Ctrl+Shift+F with it open takes the field again (it closed it).
#[test]
fn find_in_scrollback_steps_through_the_hits() {
    let (mut h, _file) = shell_harness();
    let pane = h.app.active_pane_id().unwrap();
    let cur = |h: &Harness| h.app.model.panes[&pane].search.as_ref().map(|s| (s.cur, s.hits.len()));
    h.command("find");
    assert!(!h.shows("line-09"), "scrolled off");
    h.type_text("LINE-0");
    h.frames(2);
    assert_eq!(cur(&h), Some((9, 10)), "line-00 to line-09, any case; the newest the current one");
    assert!(h.shows("10/10"));
    assert!(h.shows("line-09"), "shown as it is typed");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(cur(&h), Some((8, 10)), "Enter: up, the one before");
    assert!(h.shows("9/10"));
    for _ in 0..8 {
        h.key(Key::Enter, Modifiers::NONE);
    }
    assert_eq!(cur(&h), Some((0, 10)));
    assert!(h.shows("line-00"), "brought into view");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(cur(&h), Some((9, 10)), "and round to the newest");
    h.key(Key::Enter, Modifiers::SHIFT);
    assert_eq!(cur(&h), Some((0, 10)), "Shift+Enter: down, round to the oldest");
    h.click_icon("next, below (Shift+Enter)");
    assert_eq!(cur(&h), Some((1, 10)), "the down arrow");
    h.click_icon("previous, above (Enter)");
    assert_eq!(cur(&h), Some((0, 10)), "the up arrow");
    // Aa: the case counts, and LINE-0 is nowhere.
    let aa = find_bar_aa(&h);
    h.click(aa);
    h.frames(2);
    assert_eq!(cur(&h).map(|c| c.1), Some(0));
    assert!(h.shows("0/0"));
    h.click(aa);
    h.frames(2);
    assert_eq!(cur(&h), Some((9, 10)), "Aa again: found again, the newest");
    h.click_icon("close (Esc)");
    assert!(h.app.model.panes[&pane].search.is_none());
    // A word selected: opened with it.
    h.double_click(cell(&h, "line-00"));
    h.command("find");
    h.frames(2);
    assert_eq!(h.app.model.panes[&pane].search.as_ref().map(|s| s.query.as_str()), Some("line-00"), "the selection looked for");
    assert_eq!(cur(&h), Some((0, 1)));
    // Ctrl+Shift+F again: still open, the field taken (it closed).
    h.click(cell(&h, "word-00"));
    h.command("find");
    h.frames(2);
    assert!(h.app.model.panes[&pane].search.is_some(), "not closed");
    h.type_text("x");
    assert_eq!(h.app.model.panes[&pane].search.as_ref().map(|s| s.query.as_str()), Some("x"), "typed over what was there");
}

/// The status bar: the text and UI size buttons, and for a host whose agent
/// is not there, what is wrong and a way to try again.
#[test]
fn the_status_bar() {
    let mut h = Harness::new(json!({}));
    let low = |h: &Harness, text: &str| h.texts.iter().find(|(t, r)| t == text && r.top() > 700.0).unwrap_or_else(|| panic!("no \"{text}\" in the status bar")).1.center();
    let p = low(&h, "A+");
    h.click(p);
    assert_eq!(h.app.model.settings.font_size, 15.0);
    let p = low(&h, "A\u{2212}");
    h.click(p);
    h.click(p);
    assert_eq!(h.app.model.settings.font_size, 13.0);
    let p = low(&h, "13");
    h.click(p);
    assert_eq!(h.app.model.settings.font_size, 14.0, "a click on the size: the default");
    // (The bar is at the bottom whatever the scale: found again each time.)
    let low = |h: &Harness, text: &str| h.texts.iter().filter(|(t, _)| t == text).map(|(_, r)| r.center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no \"{text}\" in the status bar"));
    let p = low(&h, "+");
    h.click(p);
    h.frames(3);
    assert_eq!(h.app.model.settings.ui_scale, 1.1);
    let p = low(&h, "110%");
    h.click(p);
    h.frames(3);
    assert_eq!(h.app.model.settings.ui_scale, 1.0);
    let p = low(&h, "\u{2212}");
    h.click(p);
    h.frames(3);
    assert_eq!(h.app.model.settings.ui_scale, 0.9);
    h.command("ui_default");
    h.frames(3);
    // The size of the terminal, in characters.
    let pane = h.app.active_pane_id().unwrap();
    let (cols, rows) = (h.app.model.panes[&pane].term.cols, h.app.model.panes[&pane].term.rows);
    assert!(h.shows(&format!("{cols}\u{00d7}{rows}")));
    // The agent of this host ends at once: said, with a way to try again
    // and to give a password.
    assert!(h.wait_for(20.0, |h| h.shows("agent offline")), "the agent's state");
    h.click_text("password\u{2026}");
    assert!(h.app.model.auth.prompt.as_ref().is_some_and(|a| a.0 == "t"), "asks for this host's password");
    h.key(Key::Escape, Modifiers::NONE);
    h.app.model.auth.prompt = None;
    h.frames(2);
    h.click_text("reconnect");
    assert!(h.wait_for(20.0, |h| h.shows("agent connecting")) || h.shows("agent offline"), "it tried again");
}

/// weft with the side panel on a small source tree on this PC:
/// src/main.rs, src/lib.rs, docs/guide.md, readme.md.
fn tree_harness() -> (Harness, String) {
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    let root = h.dir.join("tree");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {\n    println!(\"needle here\");\n}\n").unwrap();
    std::fs::write(root.join("src/lib.rs"), "// Needle two\n").unwrap();
    std::fs::write(root.join("docs/guide.md"), "# Guide\n\nnothing to find\n").unwrap();
    std::fs::write(root.join("readme.md"), "read me\n").unwrap();
    let dir = root.display().to_string().replace('\\', "/");
    h.app.set_root("local", &dir);
    assert!(h.wait_for(20.0, |h| h.has("src") && h.has("readme.md")), "the folder is listed");
    (h, dir)
}

/// Go to a tab of the side panel: the ones a narrow panel has no room for
/// are in its list ("7 tabs ▾").
fn side_tab(h: &mut Harness, name: &str) {
    if !h.has(name) {
        let more = h.at_exact("7 tabs \u{25be}");
        h.click(more);
        h.frames(2);
    }
    let tab = h.at_exact(name);
    h.click(tab);
    h.frames(2);
}

/// Type into a text field that already has the keyboard, in place of what
/// is in it.
fn retype(h: &mut Harness, text: &str) {
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text(text);
    h.frames(2);
}

/// The filter in Files finds names anywhere under the folder: fuzzy, or a
/// regex (said when it can't be read); a click selects, a double click
/// opens, Enter opens the first, the menu copies the path or shows the
/// file in the tree.
#[test]
fn the_files_filter_finds_names() {
    let (mut h, dir) = tree_harness();
    let field = h.at("fuzzy: letters in order");
    h.click(field);
    h.type_text("main");
    assert!(h.wait_for(20.0, |h| h.shows("1 match \u{00b7} 6 names")), "one of the six names matches");
    assert!(!h.has("readme.md"), "the tree gives way to the results");
    let row = h.at("main.rs   src");
    h.click(row);
    assert_eq!(h.app.win.side.selected.as_deref(), Some(format!("{dir}/src/main.rs").as_str()));
    h.right_click(row);
    h.click_text("Copy path");
    h.frames(2);
    assert_eq!(h.copied.as_deref(), Some(format!("{dir}/src/main.rs").as_str()));
    h.double_click(row);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.host == "local" && f.path.ends_with("src/main.rs"))), "a double click opens it");
    // Nothing matches; a regex that can't be read says so; one that can finds.
    h.click(field);
    retype(&mut h, "zzzz");
    assert!(h.shows("0 matches"));
    let mode = h.at_exact("fuzzy");
    h.click(mode);
    let regex = h.at_exact("regex");
    h.click(regex);
    assert_eq!(h.app.model.settings.find_mode, crate::find::MatchMode::Regex);
    h.click(field);
    retype(&mut h, "(");
    assert!(!h.shows("matches") && !h.shows("1 match"), "no count for a pattern that can't be read");
    retype(&mut h, "^src/.*\\.rs$");
    assert!(h.shows("2 matches"), "src/main.rs and src/lib.rs");
    // Enter opens the first result.
    retype(&mut h, "guide");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.path.ends_with("docs/guide.md"))), "Enter opens the first");
    // Show in the tree: the filter goes, its folder opens, it is selected.
    let row = h.at("guide.md   docs");
    h.right_click(row);
    h.click_text("Show in the tree");
    assert!(h.app.win.side.filter.is_empty());
    assert_eq!(h.app.win.side.selected.as_deref(), Some(format!("{dir}/docs/guide.md").as_str()));
    assert!(h.app.win.side.expanded.contains(&("local".to_string(), format!("{dir}/docs"))));
    assert!(h.wait_for(20.0, |h| h.has("guide.md") && h.has("readme.md")), "the tree again, with docs open");
}

/// Show in the tree, of a file found far down a long folder (below what
/// fits): its folders opened, it selected and scrolled to, in view (it was
/// selected out of sight, as if nothing happened).
#[test]
fn show_in_the_tree_scrolls_to_it() {
    use crate::app::Region;
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    let root = h.dir.join("long");
    std::fs::create_dir_all(root.join("big")).unwrap();
    for i in 0..80 {
        std::fs::write(root.join("big").join(format!("a{i:02}.txt")), "").unwrap();
    }
    std::fs::write(root.join("big").join("zzz_target.txt"), "").unwrap();
    let dir = root.display().to_string().replace('\\', "/");
    h.app.set_root("local", &dir);
    assert!(h.wait_for(20.0, |h| h.has("big")), "listed");
    let field = h.at("fuzzy: letters in order");
    h.click(field);
    h.type_text("target");
    assert!(h.wait_for(20.0, |h| h.shows("1 match")), "found");
    let row = h.at("zzz_target.txt");
    h.right_click(row);
    h.click_text("Show in the tree");
    let side = |h: &Harness| h.app.win.panel_rects.iter().find(|(p, _)| p.region == Region::Side).map(|(_, r)| *r).unwrap();
    assert!(
        h.wait_for(20.0, |h| h.has("a79.txt") && h.find("zzz_target.txt").is_some_and(|r| side(h).contains(r.center()))),
        "in view in the tree: {:?}",
        h.find("zzz_target.txt")
    );
    assert!(!h.has("a00.txt"), "scrolled to it, far below the first");
    assert_eq!(h.app.win.side.selected.as_deref(), Some(format!("{dir}/big/zzz_target.txt").as_str()));
    assert!(h.app.win.side.reveal.is_none(), "scrolled once, then left to the wheel");
}

/// The menu of the text `on` (one containing it), opened by a right click:
/// `item` is then on screen. Once in some tens of runs of the whole suite
/// the first right click in the Search tab opens nothing (not seen when
/// the test runs alone, and not yet explained): it is said, and tried
/// once more, the place looked up again.
fn menu_on(h: &mut Harness, on: &str, item: &str) {
    for attempt in 0..2 {
        let at = h.at(on);
        h.right_click(at);
        if h.shows(item) {
            return;
        }
        eprintln!("NOTE menu_on: no menu on \"{on}\" at {at:?} (attempt {attempt}); it is now at {:?}", h.find(on));
        h.frames(3);
    }
    panic!("no menu with \"{item}\" on \"{on}\"");
}

/// The Search tab finds text in the files under the folder: the matches by
/// file, a click opens at the line, the menu copies or shows in Files;
/// ignore case counts.
#[test]
fn the_search_tab_finds_text_in_files() {
    let (mut h, dir) = tree_harness();
    side_tab(&mut h, "Search");
    assert!(h.app.win.side.tab == crate::app::SideTab::Search, "from the list: the panel is too narrow for five tabs");
    assert!(h.shows(&format!("in local:{dir}")));
    // Every control of the tab is inside the panel, narrow as it is (the
    // Search button was cut off at its edge).
    let tab = h.at_exact("Search");
    let button = h.texts.iter().filter(|(t, _)| t == "Search").map(|(_, r)| *r).max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
    let hidden = h.find("hidden").unwrap();
    let edge = h.app.win.panel_rects.values().find(|r| r.contains(tab)).expect("the side panel").right();
    assert!(button.top() > tab.y + 20.0, "the button, not the tab");
    assert!(button.right() <= edge && hidden.right() <= edge, "Search {button:?} and hidden {hidden:?} are within the panel, which ends at {edge}");
    let field = h.at(h.app.win.side.grep_mode.line_hint());
    h.click(field);
    h.type_text("needle");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| h.app.win.side.grep.is_some() && !h.app.win.side.grep_busy), "the search came back");
    let n = |h: &Harness| h.app.win.side.grep.as_ref().and_then(|g| g["hits"].as_array().map(|a| a.len())).unwrap_or(0);
    let both = n(&h);
    assert!(h.shows(&format!("{both} matches")));
    // With the case counting only "needle here" is left (or, the other way
    // round, "Needle two" joins it).
    h.click_text("ignore case");
    h.click(field);
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| !h.app.win.side.grep_busy && n(h) != both), "the case changes what is found");
    assert_eq!((both.min(n(&h)), both.max(n(&h))), (1, 2), "one with the case, two without");
    // A click on a line opens the file there.
    let line = h.at("needle here");
    h.click(line);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.host == "local" && f.path.ends_with("src/main.rs"))), "opened");
    // The menu of a line.
    menu_on(&mut h, "needle here", "Open at this line");
    assert!(h.shows("Open at this line") && h.shows("cd terminal to its folder"));
    h.click_text("Copy path:line");
    h.frames(2);
    assert_eq!(h.copied.as_deref(), Some(format!("{dir}/src/main.rs:2").as_str()));
    menu_on(&mut h, "needle here", "Copy line text");
    let item = h.at("Copy line text");
    h.click(item);
    h.frames(2);
    assert_eq!(h.copied.as_deref(), Some("println!(\"needle here\");"), "clicked at {item:?}; said: {:?}; menu still there: {}", h.app.win.toasts.iter().map(|t| &t.text).collect::<Vec<_>>(), h.shows("Copy line text"));
    // The menu of a file: show it in Files.
    // A filter left in Files is let go: it would hide the file.
    h.app.win.side.filter = "zzz".into();
    menu_on(&mut h, "src/main.rs", "Show in Files");
    h.click_text("Show in Files");
    h.frames(2);
    assert!(h.app.win.side.tab == crate::app::SideTab::Files);
    assert_eq!(h.app.win.side.selected.as_deref(), Some(format!("{dir}/src/main.rs").as_str()));
    assert_eq!(h.app.win.side.root, Some(("local".to_string(), format!("{dir}/src"))));
    assert!(h.wait_for(10.0, |h| h.app.win.side.reveal.is_none() && h.has("main.rs")), "scrolled to it");
    assert!(h.app.win.side.filter.is_empty(), "Files' filter let go");
}

/// The Commands tab lists the terminal's commands, newest first, with how
/// they ended; a click goes to one, the menu copies it or its output.
/// History has them too, from the records: found by text, in the output
/// when asked, opened with their output.
#[test]
fn the_commands_and_history_tabs() {
    let (mut h, _file) = shell_harness_in(json!({"sidebar": true}));
    let pane = h.app.active_pane_id().unwrap();
    side_tab(&mut h, "Commands");
    assert!(h.has("echo hi") && h.has("seq"), "both commands are listed");
    assert!(h.at_exact("seq").y < h.at_exact("echo hi").y, "newest first");
    assert!(h.shows("exit 3") && h.shows("100 lines") && h.shows("2 lines"));
    let row = h.at_exact("echo hi");
    h.click(row);
    assert!(h.app.model.panes[&pane].scroll > 0, "the terminal went back to it");
    assert!(h.shows("$ echo hi"));
    h.right_click(row);
    h.click_text("Copy command");
    h.frames(2);
    assert_eq!(h.copied.as_deref(), Some("echo hi"));
    h.right_click(row);
    h.click_text("Copy output");
    h.frames(2);
    assert_eq!(h.copied.as_deref().map(|s| s.trim_end()), Some("hi\nthere"));
    // History: what was recorded.
    side_tab(&mut h, "History");
    assert!(h.wait_for(20.0, |h| h.shows("2 of 2 commands")), "both were recorded: {:?}", h.texts.iter().filter(|t| t.0.contains("commands")).collect::<Vec<_>>());
    let field = h.at("search commands");
    h.click(field);
    h.type_text("echo");
    h.frames(2);
    assert!(h.shows("1 of 2 commands"));
    retype(&mut h, "there");
    assert!(h.shows("0 of 2 commands"), "not in a command");
    h.click_text("in output too");
    h.frames(2);
    assert!(h.shows("1 of 2 commands"), "but in what one printed");
    let row = h.at_exact("echo hi");
    h.right_click(row);
    h.click_text("Copy output");
    h.frames(2);
    assert_eq!(h.copied.as_deref().map(|s| s.trim_end()), Some("hi\nthere"));
    h.click(row);
    h.frames(2);
    assert!(h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.scratch && f.text.starts_with("$ echo hi\n") && f.text.contains("exit 0") && f.text.trim_end().ends_with("hi\nthere")), "the command with its output, as a file");
    h.click_text("Records\u{2026}");
    assert!(h.app.model.records_window.is_some());
}

/// History is a list to pick from, as VS Code's quick open: Ctrl+Shift+H
/// gives its field the keyboard (it did not), Down and Up choose a row,
/// Enter opens it with its output as a click does, typing starts again at
/// the first. Its mode is its own: it was the file panel's filter's, and
/// changing that one leaves History as it was.
#[test]
fn history_is_picked_from_by_keys() {
    use crate::editfind::MatchMode;
    let (mut h, _file) = shell_harness_in(json!({"sidebar": true}));
    h.command("history");
    assert!(h.wait_for(20.0, |h| h.shows("2 of 2 commands")), "both were recorded");
    let q = h.app.win.side_id("records-q");
    assert!(h.ctx.memory(|m| m.has_focus(q)), "the field has the keyboard");
    h.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(h.app.win.records_sel, 1, "the second row: echo hi (newest first)");
    h.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(h.app.win.records_sel, 1, "no row past the last");
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.scratch && f.text.starts_with("$ echo hi\n")), "opened with its output");
    assert!(h.ctx.memory(|m| m.has_focus(q)), "the field keeps the keyboard");
    h.type_text("e");
    assert_eq!(h.app.win.records_sel, 0, "typed: the first again");
    // The file panel's mode changed: History's stays.
    h.app.model.settings.history_mode = None;
    h.app.model.settings.find_mode = MatchMode::Fuzzy;
    let root = h.dir.display().to_string().replace('\\', "/");
    h.app.set_root("local", &root);
    side_tab(&mut h, "Files");
    let combo = h.at_exact("fuzzy");
    h.click(combo);
    h.click_text("regex");
    assert_eq!(h.app.model.settings.find_mode, MatchMode::Regex, "the filter's mode");
    assert_eq!(h.app.model.settings.history_mode, Some(MatchMode::Fuzzy), "History's, as it was");
}

/// "Open memo…": the memos by their first line, found by text, opened by a
/// click, deleted from the menu; New memo starts one.
#[test]
fn the_memo_picker_lists_finds_and_deletes() {
    let mut h = Harness::new(json!({}));
    let dir = h.app.memo_dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(std::path::Path::new(&dir).join("one.md"), "# Shopping\n\nmilk, eggs\n").unwrap();
    std::fs::write(std::path::Path::new(&dir).join("two.md"), "Meeting notes\n\nbudget\n").unwrap();
    h.command("open_memo");
    assert!(h.has("Shopping") && h.has("Meeting notes"), "listed by their first line");
    let field = h.at("search memos");
    h.click(field);
    h.type_text("budget");
    h.frames(2);
    assert!(h.has("Meeting notes") && !h.has("Shopping"), "found by what is in it");
    retype(&mut h, "zzzz");
    assert!(h.shows("no memo matches"));
    retype(&mut h, "shop");
    // Delete from the menu.
    let row = h.at_exact("Shopping");
    h.right_click(row);
    h.click_text("Delete this memo");
    h.frames(3);
    assert!(!std::path::Path::new(&dir).join("one.md").exists(), "the file is gone");
    h.click(field);
    retype(&mut h, "meet");
    // A click opens it and closes the window.
    let row = h.at_exact("Meeting notes");
    h.click(row);
    assert!(!h.app.win.memo_picker);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.path.ends_with("two.md") && !f.loading)), "opened in the editor");
    // New memo: one more file in the editor, the window closed.
    h.command("open_memo");
    let n = h.app.win.editor.tabs.len();
    h.click_text("New memo");
    h.frames(2);
    assert!(!h.app.win.memo_picker);
    assert_eq!(h.app.win.editor.tabs.len(), n + 1);
}

/// The editor's tab list's button ("N tabs ▾" in the editor's row).
fn editor_list_button(h: &Harness) -> egui::Pos2 {
    let editor = h.app.win.panel_rects.iter().find(|(p, _)| p.region == crate::app::Region::Editor).map(|(_, r)| *r).expect("an editor");
    h.texts.iter().find(|(t, r)| t.ends_with(" \u{25be}") && (t.ends_with("tabs \u{25be}") || t.ends_with("tab \u{25be}")) && editor.contains(r.center())).map(|(_, r)| r.center()).expect("the editor's tab list button")
}

/// The editor's tab list: every open tab by its kind, and every memo,
/// found by one search; a click there goes to the tab (the strip only
/// shows so many).
#[test]
fn the_tabs_list_shows_each_kind_and_goes_to_a_tab() {
    let mut h = Harness::new(json!({}));
    let dir = h.app.memo_dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(std::path::Path::new(&dir).join("one.md"), "# Groceries\n\nmilk\n").unwrap();
    h.app.open_scratch("alpha.txt", "a".into());
    h.app.open_scratch("beta.txt", "b".into());
    h.app.win.editor.visible = true;
    h.app.win.editor.active = 1;
    h.frames(3);
    h.click(editor_list_button(&h));
    h.frames(2);
    assert!(h.has("Files \u{00b7} 2") && h.has("Memos") && h.has("Groceries"), "{:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    // One search for tabs and memos.
    h.click(h.at("search tabs and memos"));
    h.type_text("alpha");
    h.frames(2);
    assert!(!h.has("Groceries") && h.has("Files \u{00b7} 1"), "found by name");
    // The row in the list (below the strip's tab) goes to that tab.
    let row = h.texts.iter().filter(|t| t.0 == "alpha.txt").max_by(|a, b| a.1.top().total_cmp(&b.1.top())).unwrap().1.center();
    h.click(row);
    h.frames(2);
    assert_eq!(h.app.win.editor.active, 0);
    assert!(!h.has("Files \u{00b7} 1"), "the list closed");
    h.app.win.memo_query.clear();
}

/// The tools read for long (Help, Settings, Keyboard shortcuts, the
/// serial log) open in the editor, as a tab, by a button in their title
/// bar (rule 4; VS Code's settings tab): the popup gone, the same tool
/// drawn in the tab, Esc not closing it, its command showing the tab. Its
/// "pop out" button makes it a popup again (still open); the tab's ×
/// closes it, and the tool closing itself (Help running a command) closes
/// the tab. A short tool (Fonts) has no such button.
#[test]
fn tools_open_in_the_editor() {
    use crate::tools::Tool;
    let mut h = Harness::new(json!({}));
    let tab = |h: &Harness, t: Tool| h.app.win.editor.tabs.iter().position(|e| e.tool == Some(t));
    let popup = |h: &Harness, t: Tool| crate::widgets::open_popups(&h.ctx).iter().any(|p| p.title == t.title());
    h.command("help");
    h.frames(2);
    assert!(popup(&h, Tool::Help));
    h.click_icon("open in the editor, as a tab");
    h.frames(3);
    let i = tab(&h, Tool::Help).expect("Help's tab");
    assert!(h.app.win.editor.visible && h.app.win.editor.active == i && h.app.win.tools_docked == [Tool::Help]);
    assert!(!popup(&h, Tool::Help) && !h.shows("popup \u{25b4}"), "no popup, none listed");
    assert!(h.has("Commands and keys") && h.has("Features"), "Help drawn in its tab");
    // Esc is not the tab's.
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.win.help.is_some() && tab(&h, Tool::Help).is_some(), "Esc leaves a docked tool");
    // Its command shows its tab, a file's being shown.
    open_text(&mut h, "a.txt", "a\n");
    h.frames(2);
    assert_ne!(h.app.win.editor.active, tab(&h, Tool::Help).unwrap());
    h.command("help");
    h.frames(2);
    assert_eq!(Some(h.app.win.editor.active), tab(&h, Tool::Help), "F1 shows Help's tab");
    assert!(h.has("Commands and keys"));
    // The status bar's ? as F1: the tab shown, Help kept.
    let file = h.app.win.editor.tabs.iter().position(|e| e.tool.is_none()).unwrap();
    h.app.win.editor.active = file;
    h.app.win.editor_tab_reveal = true;
    h.frames(2);
    let q = h.size.y - 12.0;
    let help_button = h.texts.iter().find(|(t, r)| t == "?" && r.center().y > q - 12.0).map(|(_, r)| r.center()).expect("the status bar's ?");
    h.click(help_button);
    h.frames(2);
    assert!(h.app.win.help.is_some() && Some(h.app.win.editor.active) == tab(&h, Tool::Help), "? shows the tab");
    // Its panel minimized: F1 brings it back.
    let editor = crate::app::PanelId::first(crate::app::Region::Editor);
    h.app.minimize_panel(editor);
    h.frames(2);
    h.command("help");
    h.frames(2);
    assert!(h.app.win.state.minimized.is_empty() && h.has("Commands and keys"), "the editor back, Help in it");
    // Pop out: a popup again, open as it was.
    h.click_icon("open as a popup again");
    h.frames(3);
    assert!(h.app.win.help.is_some() && tab(&h, Tool::Help).is_none() && h.app.win.tools_docked.is_empty());
    assert!(popup(&h, Tool::Help), "a popup again");
    // The tab's × closes it.
    h.click_icon("open in the editor, as a tab");
    h.frames(3);
    let i = tab(&h, Tool::Help).unwrap();
    h.app.ask_close_files(i, crate::app::CloseWhich::This);
    h.frames(3);
    assert!(h.app.win.help.is_none() && tab(&h, Tool::Help).is_none() && h.app.win.tools_docked.is_empty(), "closed with its tab");
    // Help closing itself (a command run from it) takes its tab.
    h.command("help");
    h.frames(2);
    h.click_icon("open in the editor, as a tab");
    h.frames(3);
    assert!(tab(&h, Tool::Help).is_some());
    h.app.win.help = None;
    h.frames(3);
    assert!(tab(&h, Tool::Help).is_none() && h.app.win.tools_docked.is_empty(), "its tab gone with it");
    // Settings, the same way (weft's one, drawn in this window's editor).
    h.command("settings");
    h.frames(2);
    h.click_icon("open in the editor, as a tab");
    h.frames(3);
    assert!(tab(&h, Tool::Settings).is_some() && h.app.model.settings_window.is_some() && !popup(&h, Tool::Settings));
    assert!(h.has("General") && h.has("Hosts"), "Settings drawn in its tab");
    // Its tab closed with settings.json edits not applied: kept, a popup.
    h.app.model.settings_window.as_mut().unwrap().text.push(' ');
    let i = tab(&h, Tool::Settings).unwrap();
    h.app.ask_close_files(i, crate::app::CloseWhich::This);
    h.frames(3);
    assert!(tab(&h, Tool::Settings).is_none() && h.app.model.settings_window.as_ref().is_some_and(|w| w.text != w.shown), "the edits kept");
    assert!(popup(&h, Tool::Settings), "in its popup");
    h.app.close_tool(Tool::Settings);
    h.frames(3);
    assert!(tab(&h, Tool::Settings).is_none());
    // The keyboard in a popup (Help's search): the tab keys are no panel's.
    h.command("new_tab");
    h.frames(2);
    h.command("help");
    h.frames(3);
    let (tabs, files) = (h.app.win.tabs.len(), h.app.win.editor.tabs.len());
    h.command("close_tab");
    h.frames(2);
    assert_eq!((h.app.win.tabs.len(), h.app.win.editor.tabs.len()), (tabs, files), "Ctrl+F4 in Help closes no tab under it");
    h.app.close_tool(Tool::Help);
    h.frames(2);
    // A short one has no such button.
    h.command("fonts");
    h.frames(2);
    assert!(popup(&h, Tool::Fonts) && !h.icons.iter().any(|(t, _)| t.contains("open in the editor")), "Fonts stays a popup");
}

/// A popup (a tool panel: Help, Settings…) is minimized by the – in its
/// title bar into the status bar, as a taskbar's: there a button brings it
/// back, Esc passes it by, and "N popups ▴" lists them all to bring one
/// to the front, minimize or close it (one or all). Two minimized are
/// "2 minimized ▴", with the panels minimized. The commands minimize all
/// and bring them back; in focus mode (no status bar) they wait in a
/// corner. A question (unsaved changes) has no –. The window's state
/// (`tools_min`) says which are minimized.
#[test]
fn popups_minimize_into_the_status_bar() {
    use crate::tools::Tool;
    let mut h = Harness::new(json!({}));
    let pane = h.app.active_pane_id().unwrap();
    let in_terminal = |h: &Harness| h.ctx.memory(|m| m.focused()) == Some(egui::Id::new(("pane", pane)));
    let min = |h: &Harness, t: &str| {
        let t = Tool::of_title(t).unwrap();
        assert_eq!(crate::widgets::minimized(&h.ctx, t.title()), h.app.win.tools_min.contains(&t), "the window's state and the dialog's agree");
        h.app.tool_minimized(t)
    };
    let bottom = |h: &Harness, t: &str| {
        let y = h.ctx.screen_rect().bottom() - 30.0;
        h.texts.iter().find(|(s, r)| s == t && r.top() > y).map(|(_, r)| r.center())
    };
    h.command("help");
    h.frames(2);
    assert!(h.app.win.help.is_some() && h.icons.iter().any(|(t, _)| t.starts_with("minimize")));
    h.click_icon("minimize: kept in the status bar");
    h.frames(2);
    assert!(h.app.win.help.is_some() && min(&h, "Help"), "minimized, still open");
    assert!(in_terminal(&h), "the keyboard back to the terminal, as when closed");
    assert!(bottom(&h, "Help").is_some(), "Help waits in the status bar");
    assert!(h.has("1 popup \u{25b4}"));
    // Esc passes it by.
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.win.help.is_some(), "Esc does not close a minimized window");
    // Its command brings it back, as its button does.
    h.command("help");
    h.frames(2);
    assert!(!min(&h, "Help") && bottom(&h, "Help").is_none(), "F1 brings a minimized Help back");
    // Closed while minimized, it opens again shown.
    h.click_icon("minimize: kept in the status bar");
    h.frames(2);
    h.app.win.help = None;
    h.frames(2);
    h.command("help");
    h.frames(2);
    assert!(!min(&h, "Help") && bottom(&h, "Help").is_none(), "opened again: shown, not minimized");
    h.click_icon("minimize: kept in the status bar");
    h.frames(2);
    let chip = bottom(&h, "Help").expect("Help waits in the status bar");
    h.click(chip);
    h.frames(2);
    assert!(!min(&h, "Help") && bottom(&h, "Help").is_none(), "brought back");
    // The list: two popups; close Help from it.
    h.command("settings");
    h.frames(2);
    let list = h.at("2 popups \u{25b4}");
    h.click(list);
    h.frames(2);
    assert!(h.has("Help") && h.has("Settings") && h.has("Minimize all") && h.has("Close all"));
    let close_all = h.texts.iter().find(|(s, _)| s == "Close all").unwrap().1;
    assert!(close_all.bottom() < list.y - 6.0, "the list opens upward, above its button: {close_all:?} {list:?}");
    let help_row = h.texts.iter().filter(|(s, _)| s == "Help").map(|(_, r)| *r).max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
    let close = h.icons.iter().filter(|(t, r)| t == "close" && (r.center().y - help_row.center().y).abs() < 8.0).map(|(_, r)| r.center()).next().expect("Help's × in the list");
    h.click(close);
    h.frames(3);
    assert!(h.app.win.help.is_none() && h.app.model.settings_window.is_some(), "closed from the list");
    // The commands: all minimized, all back.
    h.command("help");
    h.frames(2);
    h.command("minimize_windows");
    h.frames(2);
    assert!(min(&h, "Help") && min(&h, "Settings"));
    // Two: in the list of what is minimized.
    let mins = bottom(&h, "2 minimized \u{25b4}").expect("the minimized list's button");
    h.click(mins);
    h.frames(2);
    assert!(h.has("Help") && h.has("Settings") && h.has("Restore all"), "both listed");
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(min(&h, "Help") && min(&h, "Settings"), "Esc closed the list, not them");
    // Focus mode: in a corner.
    h.command("focus_mode");
    h.frames(3);
    assert!(h.has("2 minimized \u{25b4}"), "the minimized ones wait in a corner");
    h.command("focus_mode");
    h.frames(2);
    h.command("restore_windows");
    h.frames(2);
    assert!(!min(&h, "Help") && !min(&h, "Settings"));
    h.app.win.help = None;
    h.app.model.settings_window = None;
    h.frames(2);
    assert!(!h.texts.iter().any(|(s, _)| s.ends_with("popup \u{25b4}") || s.ends_with("popups \u{25b4}")), "none open: no list");
    // A question has no –.
    open_text(&mut h, "q.txt", "q\n");
    let d = h.app.win.editor.tabs[0].doc;
    h.app.model.docs[d].dirty = true;
    h.app.ask_close_files(0, crate::app::CloseWhich::This);
    h.frames(2);
    assert!(h.shows("Unsaved changes") && !h.icons.iter().any(|(t, _)| t.starts_with("minimize:")), "a question is answered, not put aside");
    h.app.win.confirm = None;
    h.app.model.docs[d].dirty = false;
}

/// The Tabs list closes every tab of a kind: a × by the kind's heading
/// (files, Git, the open memos) and "Close file tabs" (and so on) in a
/// tab's menu. Unsaved changes are asked about first, as any close; the
/// search does not narrow it (what the × says it closes is what goes).
#[test]
fn the_tabs_list_closes_a_kind() {
    let mut h = Harness::new(json!({}));
    // (Room for its tabs whatever the fonts' widths.)
    h.size.x = 1600.0;
    let dir = h.app.memo_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let memo = format!("{}/plan.md", dir.replace('\\', "/"));
    std::fs::write(&memo, "# Plan\n\nsteps\n").unwrap();
    open_text(&mut h, "a.txt", "this is a\n");
    open_text(&mut h, "b.txt", "this is b\n");
    h.app.open_file("local", &memo, 1);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.len() == 3 && h.app.win.editor.tabs.iter().all(|t| !h.app.model.docs[t.doc].loading)));
    let names = |h: &Harness| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).map(|f| f.path.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>();
    // b has unsaved changes: asked about first, nothing closed yet.
    let b = h.app.win.editor.tabs[1].doc;
    h.app.model.docs[b].dirty = true;
    h.frames(2);
    h.click(editor_list_button(&h));
    h.frames(2);
    assert!(h.icons.iter().any(|(t, _)| t.starts_with("close the 1 memo tab")), "the open memo can be closed from its heading");
    // Narrowed to a: the × still says (and closes) both file tabs.
    h.click(h.at("search tabs and memos"));
    h.type_text("a.txt");
    h.frames(2);
    h.click_icon("close the 2 file tabs");
    h.frames(2);
    let asked = h.app.win.confirm.as_ref().map(|c| (c.ask.clone(), c.unsaved.clone()));
    assert!(matches!(asked, Some((crate::confirm::Ask::Files { which: crate::app::CloseWhich::Kind, .. }, ref u)) if u.len() == 1 && u[0].1.ends_with("b.txt")), "{asked:?}");
    assert_eq!(names(&h).len(), 3, "nothing closed before the answer");
    h.app.win.confirm = None;
    h.app.model.docs[b].dirty = false;
    h.click(editor_list_button(&h));
    h.frames(2);
    h.click_icon("close the 2 file tabs");
    h.frames(2);
    assert_eq!(names(&h), ["plan.md"], "the files closed, the memo kept");
    // A tab's menu: its kind.
    open_text(&mut h, "c.txt", "this is c\n");
    open_text(&mut h, "d.txt", "this is d\n");
    h.frames(2);
    h.right_click(h.at_exact("c.txt"));
    h.click_text("Close file tabs");
    h.frames(2);
    assert_eq!(names(&h), ["plan.md"], "the file tabs closed from a tab's menu");
    // The only one of its kind: dimmed (Close is that), nothing closed.
    h.right_click(h.at_exact("Plan"));
    h.click_text("Close memo tabs");
    h.frames(2);
    assert_eq!(names(&h), ["plan.md"], "the only memo tab: Close memo tabs does nothing");
}

/// Every search field over a list takes the keys as VS Code's quick open:
/// given the keyboard when its window or menu opens (what was typed before
/// selected, to type over), Up/Down choose, Enter takes, and a line says
/// when nothing matches. Help runs the command chosen; Keyboard shortcuts
/// finds "ctrl shift f" (words, any order: it took the text whole) and
/// Enter waits for a key for the one chosen; Memos finds a word in a
/// memo's text (it was its first two lines) and shows that line; the
/// editor's Tabs menu has a search of its own (it was the Memos window's,
/// and an empty editor cleared it at every frame); Fonts and the palette
/// say when nothing matches.
#[test]
fn list_fields_take_the_keys() {
    let mut h = Harness::new(json!({}));
    let focused = |h: &Harness, name: &str| h.ctx.memory(|m| m.has_focus(h.app.win.id(name)));
    // Help.
    h.command("help");
    h.frames(2);
    assert!(focused(&h, "help-q"), "Help's search has the keyboard");
    h.type_text("qqqzzz");
    h.frames(1);
    assert!(h.shows("nothing in Help matches"));
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("privacy records");
    h.frames(1);
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.model.records_window.is_some() && h.app.win.help.is_none(), "Enter ran the command chosen");
    h.app.model.records_window = None;
    // Keyboard shortcuts: words.
    h.command("keys");
    h.frames(2);
    assert!(focused(&h, "keys-q"));
    h.type_text("ctrl shift f");
    h.frames(1);
    assert!(h.shows("Find in scrollback"), "words, any order");
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(1);
    assert!(h.app.win.keys_window.as_ref().is_some_and(|w| w.capture.is_some()), "Enter: waits for a key for the one chosen");
    h.key(Key::Escape, Modifiers::NONE);
    h.app.win.keys_window = Some(crate::app::KeysWindow { query: "qqqzzz".into(), ..Default::default() });
    h.frames(2);
    assert!(h.shows("no command matches"));
    h.app.win.keys_window = None;
    // Memos: found in the text.
    let dir = h.app.memo_dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(std::path::Path::new(&dir).join("a.md"), "# Groceries\n\nmilk\nbread\nthe needle line\n").unwrap();
    std::fs::write(std::path::Path::new(&dir).join("b.md"), "# Plans\n\nnothing\n").unwrap();
    h.app.model.memos.cache = None;
    h.command("open_memo");
    h.frames(2);
    assert!(focused(&h, "memo-q"));
    h.type_text("needle");
    h.frames(1);
    assert!(h.has("Groceries") && !h.has("Plans") && h.shows("the needle line"), "found in its text, that line shown");
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(2);
    assert!(!h.app.win.memo_picker && h.app.win.editor.tabs.iter().any(|t| h.app.model.docs[t.doc].path.ends_with("a.md")), "Enter opened it");
    // The editor's Tabs menu: its own search; Down to the memo.
    h.app.win.editor.visible = true;
    h.frames(2);
    h.click(editor_list_button(&h));
    h.frames(2);
    let editor = h.app.win.editor_focus;
    assert!(h.ctx.memory(|m| m.has_focus(h.app.win.id(("editor-tabs", editor)).with("q"))), "the list's search has the keyboard");
    h.type_text("plans");
    h.frames(1);
    assert_eq!(h.app.win.memo_query, "needle", "the Memos window's search is its own");
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.win.editor.tabs.iter().any(|t| h.app.model.docs[t.doc].path.ends_with("b.md")), "Enter opened the memo found");
    // Fonts and the palette: said when nothing matches.
    h.command("fonts");
    h.frames(2);
    h.type_text("qqqzzz");
    h.frames(1);
    assert!(h.shows("no font matches"));
    h.app.win.font_menu = None;
    h.command("palette");
    h.type_text("qqqzzz");
    h.frames(1);
    assert!(h.shows("no command matches"));
}

/// The theme menu picks a theme (and marks it), follows the system, and
/// closes on its ×, on Esc and on a click elsewhere.
#[test]
fn the_theme_menu_picks_a_theme() {
    let mut h = Harness::new(json!({}));
    let themes: Vec<(usize, &str, &str, bool)> = crate::theme::themes().collect();
    assert!(themes.len() >= 2);
    h.click_icon("theme");
    for t in &themes {
        assert!(h.has(t.2), "{} is offered", t.2);
    }
    let other = themes.iter().find(|t| t.1 != h.app.model.settings.theme).unwrap();
    let row = h.at_exact(other.2);
    h.click(row);
    h.frames(2);
    assert_eq!(h.app.model.settings.theme, other.1);
    assert!(h.app.win.theme_menu.is_some(), "the menu stays, to try another");
    let row = h.at_exact("Follow system");
    h.click(row);
    h.frames(2);
    assert_eq!(h.app.model.settings.theme, "system");
    assert!(h.shows("dark: ") && h.shows("light: "));
    h.click_icon("close (Esc)");
    assert!(h.app.win.theme_menu.is_none());
    h.command("theme");
    assert!(h.app.win.theme_menu.is_some());
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.theme_menu.is_none(), "Esc closes it");
    h.command("theme");
    h.click(egui::pos2(300.0, 500.0));
    assert!(h.app.win.theme_menu.is_none(), "a click elsewhere closes it");
}

/// Fonts: the built-in ones and the filter; a click sets the terminal
/// font, the other tab the icon font; a file that is no font is said to be
/// none, and the built-in font is used.
#[test]
fn the_font_window_sets_fonts() {
    let mut h = Harness::new(json!({}));
    h.command("fonts");
    assert!(h.shows("Built in (Nerd Fonts)") && h.shows("Installed on this computer"));
    let builtin: Vec<(&str, &str)> = crate::theme::BUILTIN_FONTS.iter().map(|f| (f.0, f.1)).collect();
    let before = h.app.model.settings.term_font.clone();
    let other = builtin.iter().find(|f| f.0 != before).unwrap();
    assert!(h.shows(&format!("now: {}", crate::theme::font_label(&before))));
    // The filter leaves the fonts whose name has the text.
    let field = h.at("filter fonts");
    h.click(field);
    let part = |name: &str| name.chars().take(name.chars().count() - 1).collect::<String>().to_lowercase();
    h.type_text(&part(other.1));
    h.frames(2);
    for f in builtin.iter().filter(|f| !f.1.to_lowercase().contains(&part(other.1))) {
        assert!(!h.has(f.1), "{} is filtered out", f.1);
    }
    let row = h.at_exact(other.1);
    h.click(row);
    h.frames(3);
    assert_eq!(h.app.model.settings.term_font, other.0);
    assert!(h.shows(&format!("now: {}", crate::theme::font_label(other.0))));
    // The icon font is set from its own tab, and leaves the terminal font.
    h.click_text("Icon font");
    h.frames(2);
    let icon_before = h.app.model.settings.icon_font.clone();
    let icon = builtin.iter().find(|f| f.0 != icon_before).unwrap();
    // (The sample line is as tall as its font: the field has moved.)
    let field = h.at_exact(&part(other.1));
    h.click(field);
    retype(&mut h, &part(icon.1));
    let row = h.at_exact(icon.1);
    h.click(row);
    h.frames(3);
    assert_eq!(h.app.model.settings.icon_font, icon.0);
    assert_eq!(h.app.model.settings.term_font, other.0);
    // A file that is no font: said, and the font stays.
    h.click_text("Terminal font");
    let bad = h.dir.join("not-a-font.ttf");
    std::fs::write(&bad, "this is text").unwrap();
    let path = h.at("or a font file");
    h.click(path);
    h.type_text(&bad.display().to_string());
    h.frames(2);
    let use_it = h.at_exact("Use");
    h.click(use_it);
    h.frames(3);
    assert!(h.app.win.toasts.iter().any(|t| t.text.contains("using the built-in font")), "weft says it can't be read: {:?}", h.app.win.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    assert!(h.shows("Built in (Nerd Fonts)"), "and still draws its text, in the built-in font");
    h.key(Key::Escape, Modifiers::NONE);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.font_menu.is_none());
}

/// Privacy: what is kept, switched off and on, deleted; the password rules.
#[test]
fn the_privacy_window_keeps_and_deletes() {
    use crate::records::Item;
    let (mut h, _file) = shell_harness_in(json!({}));
    h.command("privacy");
    assert!(h.shows("Kept in ") && h.shows("ssh passwords in memory") && h.shows("0 held now"));
    for item in Item::ALL {
        assert!(h.shows(item.label()), "{} has its row", item.label());
    }
    // Commands are being recorded; switched off, the History tab says so.
    assert!(h.app.model.settings.records.commands.on);
    h.click_text(Item::Commands.label());
    h.frames(2);
    assert!(!h.app.model.settings.records.commands.on, "a click on its name switches it off");
    h.click_text(Item::Commands.label());
    h.frames(2);
    assert!(h.app.model.settings.records.commands.on);
    // Delete all commands: the files go, and History is empty.
    let root = h.app.model.data.root.clone();
    assert!(Item::Commands.size(&root) > 0, "the two commands were recorded");
    let commands_y = h.at(Item::Commands.label()).y;
    let delete = h.texts.iter().filter(|(t, _)| t == "Delete\u{2026}").map(|(_, r)| r.center()).min_by(|a, b| (a.y - commands_y).abs().total_cmp(&(b.y - commands_y).abs())).unwrap();
    h.click(delete);
    h.click_text(&format!("Delete all {}", Item::Commands.label().to_lowercase()));
    h.frames(3);
    assert_eq!(Item::Commands.size(&root), 0, "deleted");
    assert!(h.app.win.toasts.iter().any(|t| t.text.contains("deleted")));
    // Encrypting passwords in memory is a switch here, kept in settings.
    let enc = h.app.model.settings.passwords.encrypt;
    h.click_text("Encrypt them");
    h.frames(2);
    assert_eq!(h.app.model.settings.passwords.encrypt, !enc);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.model.records_window.is_none());
}

/// Open a file of this PC in the editor, with this text in it.
/// A find bar's Aa (the case button): the lowest one above the status
/// bar (whose Aa is the fonts').
fn find_bar_aa(h: &Harness) -> egui::Pos2 {
    let bar = h.size.y - 24.0;
    h.texts.iter().filter(|(t, r)| t == "Aa" && r.bottom() < bar).map(|(_, r)| r.center()).max_by(|a, b| a.y.total_cmp(&b.y)).expect("a find bar's Aa")
}

fn open_text(h: &mut Harness, name: &str, text: &str) -> (std::path::PathBuf, String) {
    let file = h.dir.join(name);
    std::fs::write(&file, text).unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.path == path && !f.loading)), "{name} is open");
    h.frames(2);
    (file, path)
}

/// The tab keys act on the panel with the keyboard (docs/architecture.md
/// 1.1, rule 2): clicked in an editor, Ctrl+Tab, Alt+number, Ctrl+F4 and
/// the tab list are its tabs'; in the side panel, its views; in a
/// terminal, its tabs again. (They were always the terminal's.)
#[test]
fn tab_keys_follow_the_focused_panel() {
    use crate::app::{Region, SideTab};
    let mut h = Harness::new(json!({}));
    h.command("new_tab");
    for name in ["a.txt", "b.txt", "c.txt"] {
        open_text(&mut h, name, &format!("this is {name}\n"));
    }
    h.app.win.state.sidebar = true;
    h.frames(2);
    let rect = |h: &Harness, r: Region| h.app.win.panel_rects.iter().find(|(p, _)| p.region == r).map(|(_, r)| *r).unwrap();
    let terms = h.app.win.active_tab;
    // In the editor.
    let ed = rect(&h, Region::Editor);
    h.click(egui::pos2(ed.center().x, ed.bottom() - 40.0));
    h.frames(1);
    assert_eq!(h.app.win.editor.active, 2);
    h.key(Key::Tab, CTRL);
    assert_eq!((h.app.win.editor.active, h.app.win.active_tab), (0, terms), "Ctrl+Tab: the editor's next (round), the terminal's unchanged");
    h.key(Key::Num2, ALT);
    assert_eq!(h.app.win.editor.active, 1, "Alt+2: the editor's second");
    h.key(Key::Tab, CTRL_SHIFT);
    assert_eq!(h.app.win.editor.active, 0, "Ctrl+Shift+Tab");
    h.key(Key::F4, CTRL);
    h.frames(2);
    let names: Vec<String> = h.app.win.editor.tabs.iter().map(|t| h.app.model.docs[t.doc].path.rsplit('/').next().unwrap().to_string()).collect();
    assert_eq!(names, ["b.txt", "c.txt"], "Ctrl+F4 closed the editor's tab");
    assert_eq!(h.app.win.tabs.len(), 2, "not a terminal tab");
    h.key(Key::A, CTRL_SHIFT);
    h.frames(2);
    let editor = h.app.win.editor_focus;
    assert!(h.ctx.memory(|m| m.is_popup_open(h.app.win.id(("editor-tabs", editor)))), "Ctrl+Shift+A: the editor's list");
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(1);
    // In the side panel: its views.
    let side = rect(&h, Region::Side);
    h.click(egui::pos2(side.center().x, side.bottom() - 40.0));
    h.frames(1);
    let was = h.app.win.side.tab;
    h.key(Key::Tab, CTRL);
    h.frames(1);
    assert!(h.app.win.side.tab != was && h.app.win.editor.active == 0, "Ctrl+Tab: the next view");
    h.key(Key::Num1, ALT);
    h.frames(1);
    assert_eq!(h.app.win.side.tab, SideTab::Files, "Alt+1: the first view");
    // In the terminal again.
    let pane = h.app.win.pane_rects.first().map(|(_, r)| *r).unwrap();
    h.click(pane.center());
    h.frames(1);
    h.key(Key::Tab, CTRL);
    assert_eq!(h.app.win.active_tab, (terms + 1) % 2, "Ctrl+Tab: the terminal's next");
}

/// Find in the editor goes from the cursor, as VS Code (it went to the
/// first match in the file): opened from a word selected, that one; typed
/// with the cursor further on, the next after it, round past the end; more
/// typed, the same one while it still matches.
#[test]
fn editor_find_goes_from_the_cursor() {
    let mut h = Harness::new(json!({}));
    let (_file, path) = open_text(&mut h, "three.txt", "cat\ncat\ncat\n");
    let id = crate::app::editor_id(h.app.win.win_no, h.app.win.editor.active, &path);
    let place = |h: &mut Harness, a: usize, b: usize| {
        let mut st = egui::TextEdit::load_state(&h.ctx, id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
        st.store(&h.ctx, id);
        h.ctx.memory_mut(|m| m.request_focus(id));
        h.frames(2);
    };
    // The second "cat" selected: Ctrl+F finds it, that one.
    place(&mut h, 4, 7);
    h.key(Key::F, Modifiers::CTRL);
    h.frames(2);
    assert!(h.shows("2/3"), "the one selected");
    h.key(Key::Escape, Modifiers::NONE);
    h.app.win.editor.find = None;
    // The cursor in the second: the third is next.
    place(&mut h, 5, 5);
    h.key(Key::F, Modifiers::CTRL);
    h.frames(1);
    h.type_text("ca");
    h.frames(2);
    assert!(h.shows("3/3"), "the next after the cursor");
    h.type_text("t");
    h.frames(2);
    assert!(h.shows("3/3"), "the same one, still matching");
    // After the last: round to the first.
    h.key(Key::Escape, Modifiers::NONE);
    h.app.win.editor.find = None;
    place(&mut h, 11, 11);
    h.key(Key::F, Modifiers::CTRL);
    h.frames(1);
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("cat");
    h.frames(2);
    assert!(h.shows("1/3"), "round past the end");
}

/// Find in the editor counts the matches (with or without the case), steps
/// through them and round, replaces one or all, reads a regex with groups,
/// says when nothing matches or the pattern can't be read.
#[test]
fn find_and_replace_in_the_editor() {
    let mut h = Harness::new(json!({}));
    let (_file, path) = open_text(&mut h, "words.txt", "cat dog cat\nCat bird\ncat\n");
    let text = |h: &Harness| h.app.model.docs.iter().find(|(_, f)| f.path == path).unwrap().1.text.clone();
    let cur = |h: &Harness| h.app.win.editor.find.as_ref().map(|b| b.cur);
    h.click_text("Find");
    h.type_text("cat");
    h.frames(2);
    assert!(h.shows("1/4"), "four, in any case");
    // Aa: the case counts.
    let aa = find_bar_aa(&h);
    h.click(aa);
    h.frames(2);
    assert!(h.shows("1/3"), "three as typed");
    // Enter, Shift+Enter, F3 and the arrows step, and go round.
    let field = h.at_exact("cat");
    h.click(field);
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(cur(&h), Some(1));
    h.key(Key::Enter, Modifiers::SHIFT);
    assert_eq!(cur(&h), Some(0));
    h.key(Key::Enter, Modifiers::SHIFT);
    assert_eq!(cur(&h), Some(2), "round to the last");
    h.key(Key::F3, Modifiers::NONE);
    assert_eq!(cur(&h), Some(0), "F3: the next, round to the first");
    h.key(Key::F3, Modifiers::SHIFT);
    assert_eq!(cur(&h), Some(2));
    let down = h.at_exact("\u{2193}");
    h.click(down);
    assert_eq!(cur(&h), Some(0));
    let up = h.at_exact("\u{2191}");
    h.click(up);
    assert_eq!(cur(&h), Some(2));
    h.click(down);
    assert!(h.shows("1/3"));
    // Replace: this match, then all of them; the file is unsaved.
    let rep = h.at_exact("replace");
    h.click(rep);
    let with = h.at("replace with");
    h.click(with);
    h.type_text("fox");
    h.frames(2);
    let one = h.at_exact("Replace");
    h.click(one);
    h.frames(2);
    assert_eq!(text(&h), "fox dog cat\nCat bird\ncat\n", "the current match");
    assert!(h.shows("1/2"));
    let all = h.at_exact("All");
    h.click(all);
    h.frames(2);
    assert_eq!(text(&h), "fox dog fox\nCat bird\nfox\n", "every match; Cat is another word");
    assert!(h.shows("no match"));
    assert!(h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.path == path && f.dirty), "the file has changes to save");
    // A regex with a group; one that can't be read is said.
    h.app.win.editor.find.as_mut().unwrap().mode = crate::editfind::MatchMode::Regex;
    h.click(field);
    retype(&mut h, "(");
    let counted = h.texts.iter().any(|(t, _)| t.split_once('/').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && a.chars().chain(b.chars()).all(|c| c.is_ascii_digit())));
    assert!(!h.has("no match") && !counted, "a pattern that can't be read has no count");
    assert!(h.shows("unclosed group"), "it says what is wrong with it");
    retype(&mut h, "(\\w+) bird");
    assert!(h.shows("1/1"));
    h.app.win.editor.find.as_mut().unwrap().replace.clear();
    h.frames(2);
    assert!(h.shows("$1, $2: groups"), "the empty replace field says how groups are written");
    h.app.win.editor.find.as_mut().unwrap().replace = "$1 fish".into();
    h.frames(2);
    let all = h.at_exact("All");
    h.click(all);
    h.frames(2);
    assert_eq!(text(&h), "fox dog fox\nCat fish\nfox\n");
    // Every part of the bar is inside the window, in an editor this narrow
    // too (its × was past the edge, out of reach).
    let close = h.icons.iter().find(|(t, _)| t == "close (Esc)").unwrap().1;
    assert!(close.right() <= h.size.x && close.left() > h.size.x / 2.0, "the × is in the editor: {close:?}");
    assert!((close.center().y - h.at_exact("replace").y).abs() < 6.0, "and on the bar's line, not alone on the next");
    h.click_icon("close (Esc)");
    assert!(h.app.win.editor.find.is_none());
}

/// A file that changed on disk after it was opened is not written over
/// without a word: Reload takes what is there, Overwrite what is here.
#[test]
fn a_file_changed_on_disk_is_not_written_over() {
    let mut h = Harness::new(json!({}));
    let (file, path) = open_text(&mut h, "shared.txt", "as opened\n");
    let i = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
    let change_both = |h: &mut Harness, there: &str, here: &str| {
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&file, there).unwrap();
        h.app.model.docs[h.app.win.editor.tabs[i].doc].text = here.into();
        h.app.model.docs[h.app.win.editor.tabs[i].doc].dirty = true;
        h.frames(2);
        h.click_text("Save");
        assert!(h.wait_for(20.0, |h| h.app.model.docs[h.app.win.editor.tabs[i].doc].conflict), "the save is held back");
        assert!(h.shows("The file changed on the host since it was opened."));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), there, "nothing was written");
    };
    change_both(&mut h, "theirs\n", "mine\n");
    h.click_text("Reload");
    assert!(h.wait_for(20.0, |h| h.app.model.docs[h.app.win.editor.tabs[i].doc].text == "theirs\n" && !h.app.model.docs[h.app.win.editor.tabs[i].doc].conflict), "Reload: what is on disk");
    assert!(!h.app.model.docs[h.app.win.editor.tabs[i].doc].dirty);
    change_both(&mut h, "theirs again\n", "mine again\n");
    h.click_text("Overwrite");
    assert!(h.wait_for(20.0, |_| std::fs::read_to_string(&file).unwrap() == "mine again\n"), "Overwrite: what is here");
    assert!(h.wait_for(20.0, |h| !h.app.model.docs[h.app.win.editor.tabs[i].doc].conflict && !h.app.model.docs[h.app.win.editor.tabs[i].doc].dirty));
}

/// The editor's tabs: a click shows the file, × and a middle click close
/// it, the menu closes the ones to the right, the others, all.
#[test]
fn the_editor_tabs_switch_and_close() {
    let mut h = Harness::new(json!({}));
    // Room for the four tabs whatever the fonts' widths (Linux's and
    // macOS's are wider: the strip scrolled, b out of sight).
    h.size.x = 1600.0;
    for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        open_text(&mut h, name, &format!("this is {name}\n"));
    }
    let names = |h: &Harness| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).map(|f| f.path.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&h), ["a.txt", "b.txt", "c.txt", "d.txt"]);
    let b = h.at_exact("b.txt");
    h.click(b);
    assert_eq!(h.app.win.editor.active, 1);
    assert!(h.shows("this is b.txt"));
    // The menu: to the right of b.
    h.right_click(b);
    h.click_text("Close to the right");
    h.frames(2);
    assert_eq!(names(&h), ["a.txt", "b.txt"]);
    // A middle click closes a.
    let a = h.at_exact("a.txt");
    h.frame(vec![Event::PointerMoved(a)]);
    h.frame(vec![Event::PointerButton { pos: a, button: egui::PointerButton::Middle, pressed: true, modifiers: Modifiers::NONE }]);
    h.frame(vec![Event::PointerButton { pos: a, button: egui::PointerButton::Middle, pressed: false, modifiers: Modifiers::NONE }]);
    h.frames(2);
    assert_eq!(names(&h), ["b.txt"]);
    // The × of a tab.
    open_text(&mut h, "e.txt", "this is e\n");
    let e = h.at_exact("e.txt");
    let cross = h.icons.iter().filter(|(t, r)| t.starts_with("close (middle-click") && r.left() > e.x).map(|(_, r)| r.center()).min_by(|p, q| p.x.total_cmp(&q.x)).expect("the × after e.txt");
    h.click(cross);
    h.frames(2);
    assert_eq!(names(&h), ["b.txt"]);
    // Close others, close all.
    open_text(&mut h, "f.txt", "this is f\n");
    open_text(&mut h, "g.txt", "this is g\n");
    let f = h.at_exact("f.txt");
    h.right_click(f);
    h.click_text("Close others");
    h.frames(2);
    assert_eq!(names(&h), ["f.txt"]);
    let f = h.at_exact("f.txt");
    h.right_click(f);
    h.click_text("Close all");
    h.frames(2);
    assert!(h.app.win.editor.tabs.is_empty());
}

/// A program that shows several widgets in one go, without a pause (a
/// script, say): each is on its own lines, one below the other. On
/// Windows they all came with the cursor on the first one's line and were
/// drawn on top of each other: only the last could be seen.
#[test]
fn widgets_printed_in_one_go_each_get_their_lines() {
    let body = r#"
weft(t="widget", id="t1", kind="table", rows=3, columns=["item", "count"], data=[["beta", "20"], ["alpha", "3"]])
print("item count"); print("beta 20"); print("alpha 3")
weft(t="widget", id="p1", kind="progress", rows=1, pct=40, label="copying")
print("40% copying")
weft(t="widget", id="c1", kind="choose", rows=3, options=["yes-please", "no-thanks"])
print("choose"); print("1) yes-please"); print("2) no-thanks")
weft(t="widget", id="f1", kind="files", rows=3, dir="/d", entries=[
    {"name": "subdir", "path": "/d/subdir", "dir": True, "size": 0, "mtime": 0, "mode": "drwxr-xr-x"},
    {"name": "notes.txt", "path": "/d/notes.txt", "dir": False, "size": 2048, "mtime": 0, "mode": "-rw-r--r--"}])
print("Name"); print("subdir"); print("notes.txt")
weft(t="widget", id="p1", kind="progress", rows=1, pct=60, label="copying")
"#;
    let (mut h, file) = script_harness(body, json!({}));
    let pane = h.app.active_pane_id().unwrap();
    let lines: Vec<(u64, usize)> = h.app.model.panes[&pane].widgets.iter().map(|w| (w.anchor, w.rows)).collect();
    assert_eq!(lines, [(0, 3), (3, 1), (4, 3), (7, 3)], "one below the other");
    // Each can be seen, in that order down the screen, on the lines its
    // own text was printed on.
    let ys = [h.at_exact("beta").y, h.at("60%  copying").y, h.at_exact("no-thanks").y, h.at_exact("notes.txt").y];
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "table, progress, choice, files: {ys:?}");
    for (widget, text) in [("beta", "beta 20"), ("no-thanks", "2) no-thanks"), ("notes.txt", "notes.txt ")] {
        let under = h.texts.iter().find(|(t, _)| t.starts_with(text)).unwrap_or_else(|| panic!("the line \"{text}\"")).1;
        assert!((h.at_exact(widget).y - under.center().y).abs() < under.height(), "\"{widget}\" is on the line printed as \"{text}\"");
    }
    // And each takes its clicks: the choice types its number.
    let opt = h.at_exact("no-thanks");
    h.click(opt);
    assert!(h.wait_for(20.0, |_| received(&file).lines().any(|l| l.trim() == "2")), "the program was sent \"2\": {:?}", received(&file));
}

/// A program that redraws part of its screen many times a second (a
/// spinner while it works) hides the cursor, draws, and shows it again
/// where it was: the cursor stays on, in its place, all the while. It
/// went off in every frame drawn between the two, and flickered. A
/// cursor the program hides for good does go.
#[test]
fn the_cursor_holds_still_while_a_program_redraws() {
    // Redraws 25 ms apart, each in two parts as a slow program's (or the
    // pseudo console's) come, until the test makes the stop file (a fixed
    // number of them could be over on a busy PC before the test looked).
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let stop = std::env::temp_dir().join(format!("weft-redraw-stop-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = std::fs::remove_file(&stop);
    let body = format!(
        r#"
import os
def put(s):
    sys.stdout.write(s)
    sys.stdout.flush()
put('working\r\n> ')
def after(line):
    if line.strip() == 'hide':
        put(E + '[?25l')
        return
    i = 0
    while not os.path.exists(r'{stop}') and i < 3000:
        put(E + '[?25l' + E + '[1;9H' + '|/-\\'[i % 4])
        time.sleep(0.006)
        put(E + '[2;3H' + E + '[?25h')
        time.sleep(0.02)
        i += 1
    put(E + '[1;12Hdone' + E + '[2;3H')
"#,
        stop = stop.display()
    );
    let (mut h, _file) = script_harness(&body, json!({}));
    let pane = h.app.active_pane_id().unwrap();
    h.click(egui::pos2(300.0, 500.0));
    assert!(h.app.model.panes[&pane].cursor_drawn.is_some(), "the cursor is drawn");
    // Start the redraws, and look at every frame until they are over.
    h.type_text("go");
    h.key(Key::Enter, Modifiers::NONE);
    // "Off" is a frame without the cursor though the program had it shown
    // less than the hold ago (on a busy PC the script itself can be held
    // up between hiding and showing for longer than that: then it goes,
    // as it should; the hidden frames are counted to show the test bites).
    let hold = crate::ui_term::CURSOR_HOLD;
    let (mut frames, mut off, mut elsewhere, mut hidden) = (0, 0, 0, 0);
    let mut shown_at: Option<std::time::Instant> = None;
    let mut spun = false;
    // Enough is seen at so many frames, or after six seconds on a PC so
    // busy that frames come slowly; then the program is let stop.
    let looked = std::time::Instant::now();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while std::time::Instant::now() < end && !h.shows("done") {
        if (frames >= 200 || looked.elapsed() > std::time::Duration::from_secs(6)) && !stop.exists() {
            std::fs::write(&stop, "").unwrap();
        }
        h.frames(1);
        spun |= ["|", "/", "-", "\\"].iter().any(|s| h.shows(&format!("working {s}")));
        if h.app.model.panes[&pane].term.cursor_visible {
            shown_at = Some(std::time::Instant::now());
        } else if spun {
            hidden += 1;
        }
        if spun {
            frames += 1;
            match h.app.model.panes[&pane].cursor_drawn {
                None if shown_at.is_some_and(|t| t.elapsed() + std::time::Duration::from_millis(30) < hold) => off += 1,
                None => {}
                // On the spinner's line: where the program drew, not where it keeps the cursor.
                Some(r) if (r.center().y - h.at("working").y).abs() < r.height() / 2.0 => elsewhere += 1,
                Some(_) => {}
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let _ = std::fs::remove_file(&stop);
    assert!(h.shows("done") && frames >= 10, "the redraws were seen ({frames} frames)");
    assert!(hidden > 0, "some frames were drawn while the program had the cursor hidden");
    assert_eq!((off, elsewhere), (0, 0), "of {frames} frames, the cursor was off in {off} and up at the spinner in {elsewhere}");
    // Hidden for good: gone, a moment later.
    h.type_text("hide");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(10.0, |h| !h.app.model.panes[&pane].term.cursor_visible), "the program hid it");
    assert!(h.wait_for(5.0, |h| h.app.model.panes[&pane].cursor_drawn.is_none()), "and it is no longer drawn");
}

/// A terminal that says which folder it is in (as a shell's prompt does),
/// then sits there.
fn cwd_profile(name: &str, dir: Option<&str>) -> serde_json::Value {
    let say = match dir {
        Some(d) => format!("import sys, time; sys.stdout.write(chr(27) + ']7;file://h{d}' + chr(7) + 'in {d}'); sys.stdout.flush(); time.sleep(120)"),
        None => "import time; print('nowhere', flush=True); time.sleep(120)".to_string(),
    };
    json!({"name": name, "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", say], "agent": [crate::testkit::py(), "-c", "0"]})
}

/// Files follows the terminal: the folder of the tab or pane that has the
/// keyboard, whichever way it got it (a click on a tab, a key, a click in
/// a pane, the tab before it closed). Switched on, it goes there at once;
/// switched off, it stays.
#[test]
fn files_follow_the_terminal_that_has_the_keyboard() {
    let profiles = vec![cwd_profile("aa", Some("/home/aa")), cwd_profile("bb", Some("/srv/bb")), cwd_profile("cc", Some("/var/cc"))];
    let session: Vec<_> = ["aa", "bb", "cc"].iter().map(|n| json!({"t": "Pane", "host": n, "cwd": null})).collect();
    let mut h = Harness::new(json!({"profiles": profiles, "session": session, "sidebar": true, "follow_cwd": true, "confirm_running": false}));
    let root = |h: &Harness| h.app.win.side.root.clone().map(|(host, dir)| format!("{host}:{dir}"));
    let cwd_of = |h: &Harness, host: &str| h.app.model.panes.values().find(|p| p.host == host).and_then(|p| p.term.cwd.clone());
    assert!(h.wait_for(30.0, |h| ["aa", "bb", "cc"].iter().all(|n| cwd_of(h, n).is_some())), "each terminal said where it is");
    let active = h.app.model.panes[&h.app.win.tabs[h.app.win.active_tab].active].host.clone();
    assert!(h.wait_for(10.0, |h| root(h).is_some_and(|r| r.starts_with(&format!("{active}:")))), "Files shows the active tab's folder: {:?} (active {active})", root(&h));
    // A click on a tab.
    let b = tab_at(&h, "bb \u{00b7} bb");
    h.click(b);
    assert_eq!(root(&h).as_deref(), Some("bb:/srv/bb"), "a click on the tab of bb");
    let a = tab_at(&h, "aa \u{00b7} aa");
    h.click(a);
    assert_eq!(root(&h).as_deref(), Some("aa:/home/aa"), "a click on the tab of aa");
    // The keys.
    h.key(Key::Num3, ALT);
    assert_eq!(root(&h).as_deref(), Some("cc:/var/cc"), "Alt+3");
    h.key(Key::Tab, CTRL_SHIFT);
    assert_eq!(root(&h).as_deref(), Some("bb:/srv/bb"), "Ctrl+Shift+Tab");
    // The tab closed: the one that has the keyboard now.
    h.command("close_pane");
    h.frames(3);
    let now = h.app.model.panes[&h.app.win.tabs[h.app.win.active_tab].active].host.clone();
    assert_ne!(now, "bb");
    assert!(root(&h).is_some_and(|r| r.starts_with(&format!("{now}:"))), "after closing bb, Files shows {now}'s folder: {:?}", root(&h));
    // Switched off it stays; switched on again it goes to the terminal at once.
    h.click_icon("follow the terminal's directory");
    assert!(!h.app.win.side.follow);
    let stays = root(&h);
    let other = if now == "aa" { "cc" } else { "aa" };
    let t = h.texts.iter().find(|(t, r)| t.starts_with(other) && r.top() < 40.0).map(|(_, r)| r.center()).unwrap();
    h.click(t);
    assert_eq!(root(&h), stays, "not following: the folder stays");
    h.click_icon("follow the terminal's directory");
    assert!(h.app.win.side.follow);
    assert!(root(&h).is_some_and(|r| r.starts_with(&format!("{other}:"))), "following again: {other}'s folder at once, {:?}", root(&h));
    // A split: the pane clicked on.
    h.command("split_right");
    h.frames(3);
    let panes: Vec<(usize, egui::Rect)> = h.app.win.pane_rects.clone();
    let (left, right) = {
        let mut v: Vec<_> = panes.iter().filter(|(id, _)| h.app.model.panes[id].host == other).cloned().collect();
        v.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        (v[0], v[1])
    };
    // (The new pane starts where the old one is; say it went somewhere
    // else, once it has said where it starts: else, late on a busy PC,
    // that came after and undid it.)
    assert!(h.wait_for(30.0, |h| h.app.model.panes[&right.0].term.cwd.is_some()), "the new pane said where it is");
    h.app.model.panes.get_mut(&right.0).unwrap().term.cwd = Some("/tmp/right".into());
    h.click(left.1.center());
    assert!(root(&h).is_some_and(|r| !r.ends_with("/tmp/right")), "the left pane's folder: {:?}", root(&h));
    h.click(right.1.center());
    assert_eq!(root(&h), Some(format!("{other}:/tmp/right")), "a click in the right pane");
}

/// Scrolling back a little, the cursor stays on its line and moves with
/// the text, in every frame; it goes only when its line leaves the
/// screen, and is back when the line is. (It went at the first line
/// scrolled, so near the end the wheel switched it off and on.) The
/// screen is like Claude Code's: an input line with a few lines below it.
#[test]
fn the_cursor_moves_with_the_text_while_scrolling() {
    let body = r#"
def after(line):
    sys.stdout.write(''.join('line-%02d\r\n' % i for i in range(100)))
    sys.stdout.write('> typing here\r\n  hint 1\r\n  hint 2\r\n  hint 3\r\n  hint 4' + E + '[4A' + E + '[14G')
    sys.stdout.flush()
"#;
    let (mut h, _file) = script_harness(body, json!({}));
    let pane = h.app.active_pane_id().unwrap();
    h.click(egui::pos2(400.0, 300.0));
    h.type_text("go");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| h.shows("hint 4") && h.shows("> typing here")), "the screen is drawn");
    h.frames(3);
    let home = h.app.model.panes[&pane].cursor_drawn.expect("the cursor is drawn on the input line");
    assert!((home.center().y - h.at("> typing here").y).abs() < 2.0, "on the input line");
    let ch = home.height();
    // Four lines below the input line: scrolled up to four lines it is in
    // view, and the cursor with it; from six on it is not.
    let at = egui::pos2(400.0, 300.0);
    let mut wrong = Vec::new();
    for step in (0..9).chain((0..9).rev()) {
        h.app.model.panes.get_mut(&pane).unwrap().scroll = step;
        h.frame(vec![Event::PointerMoved(at)]);
        let want = home.translate(egui::vec2(0.0, step as f32 * ch));
        let drawn = h.app.model.panes[&pane].cursor_drawn;
        let ok = match step {
            0..=4 => drawn.is_some_and(|r| (r.min - want.min).length() < 1.0),
            5 => true,
            _ => drawn.is_none(),
        };
        if !ok {
            wrong.push((step, drawn.map(|r| r.top()), want.top()));
        }
    }
    assert!(wrong.is_empty(), "wrong in {wrong:?} (scroll, cursor drawn at, its line at)");
    // The wheel: a turn up keeps it on its line while that is in view.
    h.wheel(at, 1.0, Modifiers::NONE);
    let s = h.app.model.panes[&pane].scroll;
    assert!(s > 0, "scrolled");
    if s <= 4 {
        assert_eq!(h.app.model.panes[&pane].cursor_drawn.map(|r| r.top()), Some(home.top() + s as f32 * ch), "on its line, {s} lines lower");
    }
    h.wheel(at, -1000.0, Modifiers::NONE);
    assert_eq!(h.app.model.panes[&pane].scroll, 0);
    assert_eq!(h.app.model.panes[&pane].cursor_drawn, Some(home), "back at the end, where it was");
}

/// Scrolling while a program redraws (Claude Code working, its spinner
/// on the line above the input): in every frame where the input line is
/// in view, the cursor is on it. The hold of a hidden cursor was dropped
/// at every turn of the wheel, and skipped when the line the program was
/// drawing on was out of view: the cursor flickered while scrolling.
#[test]
fn the_cursor_holds_still_while_scrolling_during_redraws() {
    // The program redraws until the test makes this file (on a busy PC
    // a fixed number of redraws could be over before the test looked).
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let stop = std::env::temp_dir().join(format!("weft-spin-stop-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = std::fs::remove_file(&stop);
    let body = format!(
        r#"
import os
def put(s):
    sys.stdout.write(s)
    sys.stdout.flush()
def after(line):
    put(''.join('line-%02d\r\n' % i for i in range(100)))
    put('working .\r\n> typing here\r\n  hint 1\r\n  hint 2\r\n  hint 3\r\n  hint 4' + E + '[4A' + E + '[14G')
    time.sleep(0.3)
    i = 0
    while not os.path.exists(r'{stop}') and i < 3000:
        # The spinner is one line above the input: hide, go there, draw,
        # come back, show.
        put(E + '[?25l' + E + '[1A' + E + '[9G' + '|/-\\'[i % 4])
        time.sleep(0.006)
        put(E + '[1B' + E + '[14G' + E + '[?25h')
        time.sleep(0.02)
        i += 1
    put(E + '[1A' + E + '[11Gdone' + E + '[1B' + E + '[14G')
"#,
        stop = stop.display()
    );
    let (mut h, _file) = script_harness(&body, json!({}));
    let pane = h.app.active_pane_id().unwrap();
    h.click(egui::pos2(400.0, 300.0));
    h.type_text("go");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| h.shows("hint 4") && h.shows("> typing here")), "the screen is drawn");
    assert!(h.wait_for(20.0, |h| ["|", "/", "-", "\\"].iter().any(|s| h.shows(&format!("working {s}")))), "the spinner turns");
    // Where the cursor is at the end, not scrolled: the input line.
    let input_y = |h: &Harness| h.at("> typing here").y;
    let hold = crate::ui_term::CURSOR_HOLD;
    let (mut frames, mut wrong, mut hidden) = (0, Vec::new(), 0);
    // (None until the cursor is first seen shown: before that it may have
    // been hidden for longer than the hold, and rightly not drawn.)
    let mut shown_at: Option<std::time::Instant> = None;
    // Enough is seen at so many frames, or after six seconds on a PC so
    // busy that frames come slowly; then the program is let stop.
    let looked = std::time::Instant::now();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut k = 0usize;
    while std::time::Instant::now() < end && !h.shows("done") {
        // Enough seen: let the program stop.
        if (frames >= 300 || looked.elapsed() > std::time::Duration::from_secs(6)) && !stop.exists() {
            std::fs::write(&stop, "").unwrap();
        }
        // The wheel, back and forth over four lines: a new place every
        // third frame.
        k += 1;
        let s = [0, 1, 2, 3, 4, 3, 2, 1][(k / 3) % 8];
        h.app.model.panes.get_mut(&pane).unwrap().scroll = s;
        h.frames(1);
        let p = &h.app.model.panes[&pane];
        if p.term.cursor_visible {
            shown_at = Some(std::time::Instant::now());
        } else {
            hidden += 1;
        }
        frames += 1;
        let line = input_y(&h);
        match p.cursor_drawn {
            Some(r) if (r.center().y - line).abs() < 2.0 => {}
            None if shown_at.is_none_or(|t| t.elapsed() + std::time::Duration::from_millis(30) >= hold) => {}
            other => wrong.push(format!(
                "scroll {s}: cursor at {:?}, input line at {line}; shown {}, at {},{} (abs {}), hidden from {:?}, last seen shown {:?} ms ago",
                other.map(|r| r.center().y),
                p.term.cursor_visible,
                p.term.cy,
                p.term.cx,
                p.term.cursor_abs(),
                p.term.hidden_from.map(|c| (c.line, c.col, c.at.elapsed().as_millis())),
                shown_at.map(|t| t.elapsed().as_millis())
            )),
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let _ = std::fs::remove_file(&stop);
    assert!(h.shows("done") && frames >= 10, "the redraws were seen ({frames} frames)");
    assert!(hidden > 0, "some frames came while the program had the cursor hidden");
    assert!(wrong.is_empty(), "of {frames} frames, {} had no cursor or one off the input line: {:?}", wrong.len(), &wrong[..wrong.len().min(8)]);
}

/// "Record this terminal" writes what the program sent (control bytes made
/// readable), what was typed, and where the cursor was drawn, each with
/// its time, to a file in data/logs; the status bar says it is on; run
/// again, it stops and says where the file is.
#[test]
fn recording_a_terminal_writes_its_traffic() {
    let body = r#"
def after(line):
    sys.stdout.write(E + '[31m' + 'got ' + line.strip() + E + '[0m\r\n')
    sys.stdout.flush()
"#;
    let (mut h, _file) = script_harness(body, json!({}));
    let pane = h.app.active_pane_id().unwrap();
    h.click(egui::pos2(400.0, 300.0));
    h.command("record_terminal");
    let path = h.app.model.panes[&pane].trace.as_ref().map(|t| t.path.clone()).expect("recording");
    assert!(path.starts_with(h.dir.join("logs")), "in data/logs: {path:?}");
    assert!(h.shows("recording "), "the status bar says so");
    h.type_text("hi");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| h.shows("got hi")), "the program answered");
    h.frames(3);
    h.command("record_terminal");
    assert!(h.app.model.panes[&pane].trace.is_none(), "stopped");
    assert!(!h.shows("\u{25cf} recording"));
    assert!(h.app.win.toasts.iter().any(|t| t.text.contains("recording stopped") && t.text.contains(&path.display().to_string())), "says where the file is");
    let log = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert!(lines.iter().all(|l| l.starts_with('+')), "every line starts with its time");
    assert!(lines.iter().any(|l| l.contains(" in ") && l.ends_with(" hi")), "what was typed: {log}");
    assert!(lines.iter().any(|l| l.contains(" in 1 \\r")), "Enter, made readable");
    // (What arrives is what Windows' console host sends: it draws the
    // program's screen again in its own words, so the colour comes, but
    // not necessarily as the program wrote it.)
    assert!(lines.iter().any(|l| l.contains(" out ") && l.contains("\\e[") && l.contains("got hi")), "what the program sent, ESC made readable: {log}");
    assert!(lines.iter().any(|l| l.contains(" cursor ")), "where the cursor was drawn");
    assert_eq!(crate::app::OutputTrace::visible(b"\x1b[?25la\\b\r\n\x07\t\xff"), "\\e[?25la\\\\b\\r\\n\\x07\\t\u{fffd}");
    // Times go up.
    let times: Vec<f64> = lines.iter().map(|l| l[1..].split(' ').next().unwrap().parse().unwrap()).collect();
    assert!(times.windows(2).all(|w| w[0] <= w[1]));
}

/// In a narrow window the tab bar's parts do not cover each other: the
/// tab, its +, the list's count (and, overflowing, the arrows),
/// the split buttons on the right each have their own room; with one tab
/// and with many. Narrower than the window goes (200, 260), the tabs are
/// cut short, not drawn over the buttons. (The ☰ and its fellows are in
/// the status bar: always there.)
#[test]
fn the_tab_bar_fits_a_narrow_window() {
    let mut h = Harness::new(json!({"profiles": [crate::testkit::idle_profile("local")], "session": [{"t": "Pane", "host": "local", "cwd": null}]}));
    for (tabs, width) in [200.0, 260.0, 330.0, 420.0, 520.0, 700.0].into_iter().map(|w| (1, w)).chain([200.0, 260.0, 330.0, 420.0, 520.0, 600.0, 700.0, 1000.0].into_iter().map(|w| (6, w))) {
        while h.app.win.tabs.len() < tabs {
            h.command("new_tab");
        }
        h.size = egui::vec2(width, 500.0);
        h.frames(4);
        // The texts as seen: cut to their clip.
        let texts: Vec<(String, egui::Rect)> = h.seen_texts().into_iter().filter(|(_, r)| r.top() < 40.0).collect();
        let tab = texts.iter().find(|(t, _)| t.starts_with("local")).map(|(_, r)| *r);
        let plus = h.icons.iter().find(|(t, _)| t.starts_with("new tab on the same host")).map(|(_, r)| *r);
        // (A tab's own × is part of the strip.)
        let right: Vec<(String, egui::Rect)> = h.icons.iter().filter(|(t, r)| r.top() < 40.0 && r.is_positive() && !t.starts_with("close (middle-click")).cloned().collect();
        assert!(h.find("\u{2630}").is_some_and(|r| r.top() > 400.0), "at {width}, {tabs} tab(s): the ☰ is there, in the status bar");
        if width >= 330.0 {
            assert!(plus.is_some(), "at {width}, {tabs} tab(s): the tab's + is there");
        }
        // (Where the buttons start: the tabs' room ends.)
        let room = right.iter().filter(|(t, _)| t.starts_with("split")).map(|(_, r)| r.left()).fold(f32::INFINITY, f32::min);
        let mut boxes: Vec<(String, egui::Rect)> = right;
        // Overflowing, the tabs' strip (all of it: its room is theirs),
        // else the tab's text.
        let overflowing = texts.iter().any(|(t, _)| t.starts_with("‹ "));
        match h.app.win.tabbar.strip.filter(|_| overflowing) {
            Some((strip, ..)) => boxes.push(("tab strip".into(), egui::Rect::from_min_max(strip.min, egui::pos2(strip.right().min(room - 1.0), strip.bottom())))),
            None => boxes.extend(tab.map(|t| ("tab text".to_string(), t))),
        }
        // The list's button and, overflowing, the arrows and the count.
        let strip: Vec<(String, egui::Rect)> = texts.iter().filter(|(t, _)| t.ends_with(" tab ▾") || t.ends_with(" tabs ▾") || t.starts_with("‹ ") || t.ends_with(" ›")).cloned().collect();
        let count = if tabs == 1 { "1 tab ▾".to_string() } else { format!("{tabs} tabs ▾") };
        if width >= 330.0 {
            assert!(strip.iter().any(|(t, _)| *t == count), "at {width}, {tabs} tab(s): the list's button, {count}");
            let arrows = strip.iter().filter(|(t, _)| t.starts_with("‹ ") || t.ends_with(" ›")).count();
            assert_eq!(arrows, if tabs > 1 && width <= 700.0 { 2 } else { 0 }, "at {width}, {tabs} tab(s): arrows when they overflow");
        }
        boxes.extend(strip);
        for (i, (a, ra)) in boxes.iter().enumerate() {
            for (b, rb) in boxes.iter().skip(i + 1) {
                assert!(!ra.shrink(1.0).intersects(rb.shrink(1.0)), "at {width}, {tabs} tab(s): \"{a}\" {ra:?} and \"{b}\" {rb:?} overlap");
            }
            assert!(ra.right() <= width + 0.5, "at {width}, {tabs} tab(s): \"{a}\" {ra:?} runs off the window");
        }
    }
}

/// Focus mode's "click to leave" label has a strip of its own above the
/// panes: it covered a split pane's zoom and close buttons. A click on it
/// still leaves focus mode.
#[test]
fn focus_mode_label_covers_nothing() {
    let mut h = Harness::new(json!({}));
    h.command("split_right");
    h.command("focus_mode");
    h.frames(3);
    let label = h.find("FOCUS").expect("the focus mode label");
    let pill = label.expand2(egui::vec2(8.0, 3.0));
    for (tip, r) in h.icons.iter() {
        assert!(!pill.intersects(*r), "the label {pill:?} covers \"{tip}\" {r:?}");
    }
    for (id, r) in &h.app.win.pane_rects {
        assert!(r.top() >= pill.bottom() - 0.5, "pane {id} {r:?} starts under the label {pill:?}");
    }
    let at = label.center();
    h.click(at);
    assert!(h.app.win.focus_mode.is_none(), "a click on the label leaves focus mode");
}

/// Zoom's "click to restore" and focus mode's "click to leave" labels,
/// alone and together: neither covers the other nor a button (in focus mode
/// the two were drawn over each other).
#[test]
fn zoom_and_focus_labels_cover_nothing() {
    let mut h = Harness::new(json!({}));
    h.command("split_right");
    let check = |h: &Harness, what: &str| {
        let labels: Vec<egui::Rect> = ["ZOOM", "FOCUS"].iter().filter_map(|l| h.find(l)).map(|r| r.expand2(egui::vec2(8.0, 3.0))).collect();
        for (i, a) in labels.iter().enumerate() {
            for b in labels.iter().skip(i + 1) {
                assert!(!a.intersects(*b), "{what}: the labels {a:?} and {b:?} overlap");
            }
            for (tip, r) in &h.icons {
                assert!(!a.intersects(*r), "{what}: a label {a:?} covers \"{tip}\" {r:?}");
            }
        }
        labels.len()
    };
    h.command("zoom");
    h.frames(3);
    assert_eq!(check(&h, "zoomed"), 1);
    h.command("focus_mode");
    h.frames(3);
    assert_eq!(check(&h, "zoomed, in focus mode"), 2);
    // Each still does what it says.
    let zoom = h.at("ZOOM");
    h.click(zoom);
    assert!(!h.app.win.tabs[h.app.win.active_tab].zoomed, "the zoom label restores the split");
    let focus = h.at("FOCUS");
    h.click(focus);
    assert!(h.app.win.focus_mode.is_none(), "the focus label leaves focus mode");
}

/// When the program in a terminal ends, its notice ("process exited …")
/// does not cover the last lines it printed: the text is raised above the
/// notice (it covered the last line, Claude Code's status line). Text that
/// does not reach that far stays where it is.
#[test]
fn the_exit_notice_covers_no_text() {
    for (lines, raised) in [(200usize, true), (3, false)] {
        let body = format!(
            r#"
import os
def after(line):
    sys.stdout.write(''.join('line-%03d\r\n' % i for i in range({lines})) + 'LAST-LINE')
    sys.stdout.flush()
    time.sleep(0.3)
    os._exit(0)
"#
        );
        let (mut h, _file) = script_harness(&body, json!({}));
        let pane = h.app.active_pane_id().unwrap();
        h.click(egui::pos2(400.0, 300.0));
        h.type_text("go");
        h.key(Key::Enter, Modifiers::NONE);
        // Where the first of them is while the program still runs.
        let first_line = "line-000".to_string();
        let running_at = if lines < 10 {
            assert!(h.wait_for(30.0, |h| h.shows("LAST-LINE")), "printed");
            h.texts.iter().find(|(t, _)| t.starts_with(first_line.as_str())).map(|(_, r)| r.top())
        } else {
            None
        };
        assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].exited && h.shows("process exited")), "the program ended ({lines} lines)");
        h.frames(3);
        let notice = h.find("process exited").unwrap();
        let last = h.find("LAST-LINE").unwrap_or_else(|| panic!("the last line is drawn ({lines} lines)"));
        assert!(last.bottom() <= notice.top(), "{lines} lines: the last line {last:?} is above the notice {notice:?}");
        // Raised only when the text reaches down to the notice, and by
        // whole rows: no line cut in two at the top (one was, under the tab
        // bar, with three lines raised for the blank rows below them).
        // (Lines above the text area are drawn too, clipped out of sight.)
        let area = h.app.win.pane_rects.iter().find(|(id, _)| *id == pane).map(|(_, r)| *r).unwrap();
        let row_top = h.app.model.panes[&pane].text_top;
        let shown: Vec<egui::Rect> = h.texts.iter().filter(|(t, r)| t.starts_with("line-") && r.bottom() > row_top + 0.5 && r.top() < area.bottom()).map(|(_, r)| *r).collect();
        let first = shown.iter().map(|r| r.top()).fold(f32::MAX, f32::min);
        assert!(shown.iter().all(|r| r.top() >= row_top - 0.5), "{lines} lines: no line cut at the top: first at {first}, text from {row_top}");
        if !raised {
            let now = h.texts.iter().find(|(t, _)| t.starts_with(first_line.as_str())).map(|(_, r)| r.top());
            assert!(running_at.is_some() && now == running_at, "{lines} lines: not raised: {now:?}, while it ran {running_at:?} (first shown at {first})");
        }
    }
}

/// Names as macOS writes them (Hangul as its separate letters, "응" as
/// ㅇ ㅡ ㅇ) are shown as syllables everywhere a name is drawn: the Files
/// tree, its path, the filter's results, the terminal's tab, the editor's
/// tab and path; the file itself opens by its own name. They showed letter
/// by letter ("ㅇㅡㅇㅇㅛㅇ…").
#[test]
fn names_from_a_mac_show_as_syllables() {
    use unicode_normalization::UnicodeNormalization;
    let nfd = |s: &str| s.nfd().collect::<String>();
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    let root = h.dir.join(nfd("응용프로그램"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(nfd("메모 파일.md")), "# 안녕\n").unwrap();
    let dir = root.display().to_string().replace('\\', "/");
    assert!(!dir.contains("응용"), "the folder's name is decomposed, as on a Mac");
    // The folder as a row of the tree above it (as in a home folder).
    let home = h.dir.display().to_string().replace('\\', "/");
    h.app.set_root("local", &home);
    assert!(h.wait_for(20.0, |h| h.shows("응용프로그램")), "the folder's row as syllables: {:?}", h.texts.iter().map(|t| &t.0).filter(|t| t.chars().any(|c| ('\u{1100}'..='\u{11ff}').contains(&c) || ('가'..='힣').contains(&c))).collect::<Vec<_>>());
    assert!(!h.texts.iter().any(|(t, _)| t.contains('\u{110b}')), "no letter of the row on its own");
    h.app.set_root("local", &dir);
    assert!(h.wait_for(20.0, |h| h.shows("파일.md")), "the file is listed as syllables: {:?}", h.texts.iter().map(|t| &t.0).filter(|t| t.contains(".md")).collect::<Vec<_>>());
    assert!(h.has("응용프로그램"), "and its folder in the path above");
    assert!(!h.texts.iter().any(|(t, _)| t.contains('\u{110b}')), "no letter is drawn on its own");
    // The terminal in that folder: its tab says so in syllables.
    let pane = h.app.active_pane_id().unwrap();
    h.app.model.panes.get_mut(&pane).unwrap().term.cwd = Some(dir.clone());
    h.frames(2);
    assert!(h.texts.iter().any(|(t, r)| t.contains("응용프로그램") && r.top() < 40.0), "the tab's title");
    // Opened: the editor's tab and path; the file is read by its own name.
    let row = h.at("파일.md");
    h.double_click(row);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.text.contains("안녕") && !f.loading)), "opened by its own name");
    h.frames(2);
    assert!(h.has("메모 파일.md"), "the editor's tab");
    assert!(h.shows("응용프로그램/메모 파일.md"), "the editor's path");
    // The filter: the result as syllables, its matched letters marked.
    let field = h.at("fuzzy: letters in order");
    h.click(field);
    h.type_text("md");
    assert!(h.wait_for(20.0, |h| h.shows("1 match")), "found");
    assert!(h.has("메모 파일.md"), "the result's name, as syllables: {:?}", h.texts.iter().map(|t| &t.0).filter(|t| t.contains("md")).collect::<Vec<_>>());
}

/// Each search opens as it was last set, also after a restart: the Search
/// panel's mode, ignore case and hidden; the editor's find mode and match
/// case; Aa of find in a terminal. (Only the Files filter, the History
/// panel and the palette kept theirs.)
#[test]
fn searches_open_as_they_were_last_set() {
    use crate::editfind::MatchMode;
    let mut h = Harness::new(json!({"sidebar": true}));
    // The Search panel.
    h.app.win.side.tab = crate::app::SideTab::Search;
    h.app.set_root("local", &h.dir.display().to_string().replace('\\', "/"));
    h.frames(2);
    h.app.win.side.grep_mode = MatchMode::Regex;
    h.app.win.side.grep_icase = false;
    h.app.win.side.grep_hidden = true;
    h.app.win.side.grep_ignored = true;
    h.frames(2);
    // The editor's find bar: glob, match case.
    let file = h.dir.join("a.txt");
    std::fs::write(&file, "one\n").unwrap();
    h.app.open_file("local", &file.display().to_string().replace('\\', "/"), 1);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)));
    h.frames(2);
    h.click_text("Find");
    {
        let bar = h.app.win.editor.find.as_mut().expect("the find bar");
        bar.mode = MatchMode::Glob;
        bar.case = true;
    }
    h.frames(2);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.win.editor.find.is_none());
    // Find in the terminal: Aa off.
    h.command("find");
    let aa = find_bar_aa(&h);
    h.click(aa);
    h.key(Key::Escape, Modifiers::NONE);
    // Reopened, as left.
    h.click_text("Find");
    assert_eq!(h.app.win.editor.find.as_ref().map(|b| (b.mode, b.case)), Some((MatchMode::Glob, true)), "the editor's find bar");
    h.key(Key::Escape, Modifiers::NONE);
    h.command("find");
    let pane = h.app.active_pane_id().unwrap();
    assert_eq!(h.app.model.panes[&pane].search.as_ref().map(|s| s.icase), Some(false), "find in the terminal");
    h.key(Key::Escape, Modifiers::NONE);
    // And after a restart.
    h.restart();
    let s = h.app.model.settings.search;
    assert_eq!((h.app.win.side.grep_mode, h.app.win.side.grep_icase, h.app.win.side.grep_hidden, h.app.win.side.grep_ignored), (MatchMode::Regex, false, true, true), "the Search panel: {s:?}");
    h.command("find");
    let pane = h.app.active_pane_id().unwrap();
    assert_eq!(h.app.model.panes[&pane].search.as_ref().map(|s| s.icase), Some(false), "find in the terminal, after a restart");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.path.ends_with("a.txt") && !f.loading)), "the file is back");
    h.frames(2);
    h.click_text("Find");
    assert_eq!(h.app.win.editor.find.as_ref().map(|b| (b.mode, b.case)), Some((MatchMode::Glob, true)), "the editor's find bar, after a restart");
}

/// Split panes are resized from the keyboard: Alt+Shift+arrow moves the
/// border of the active pane's nearest split that way by 5%, as far as a
/// drag can (10% to 90%); the keys can be changed; with no split the keys
/// stay the shell's.
#[test]
fn split_panes_resize_from_the_keyboard() {
    let mut h = Harness::new(json!({}));
    let pane = h.app.active_pane_id().unwrap();
    // No split: the keys go to the program, and nothing is said.
    h.key(Key::ArrowLeft, ALT_SHIFT);
    assert!(h.app.win.toasts.is_empty(), "with one pane the key is the shell's");
    // Left | (top / bottom): the right side split one above the other.
    h.command("split_right");
    h.command("split_down");
    h.frames(3);
    let width = |h: &Harness, id: usize| h.app.win.pane_rects.iter().find(|(p, _)| *p == id).unwrap().1.width();
    let height = |h: &Harness, id: usize| h.app.win.pane_rects.iter().find(|(p, _)| *p == id).unwrap().1.height();
    let bottom = h.app.active_pane_id().unwrap();
    let ratios = |h: &Harness| match &h.app.win.tabs[0].root {
        crate::app::Node::Split { ratio, b, .. } => match &**b {
            crate::app::Node::Split { ratio: inner, .. } => (*ratio, *inner),
            _ => panic!("the right side is split"),
        },
        _ => panic!("split"),
    };
    assert_eq!(ratios(&h), (0.5, 0.5));
    let (w0, h0) = (width(&h, bottom), height(&h, bottom));
    // Left: the border between left and right moves left; this pane widens.
    h.key(Key::ArrowLeft, ALT_SHIFT);
    h.frames(2);
    assert!((ratios(&h).0 - 0.45).abs() < 1e-4, "{:?}", ratios(&h));
    assert!(width(&h, bottom) > w0 + 10.0, "the pane on the right is wider");
    // Up: the border between top and bottom moves up; this pane grows.
    h.key(Key::ArrowUp, ALT_SHIFT);
    h.frames(2);
    assert!((ratios(&h).1 - 0.45).abs() < 1e-4, "{:?}", ratios(&h));
    assert!(height(&h, bottom) > h0 + 10.0, "the bottom pane is taller");
    // Right and down take them back.
    h.key(Key::ArrowRight, ALT_SHIFT);
    h.key(Key::ArrowDown, ALT_SHIFT);
    assert!((ratios(&h).0 - 0.5).abs() < 1e-4 && (ratios(&h).1 - 0.5).abs() < 1e-4, "{:?}", ratios(&h));
    // No further than a drag goes.
    for _ in 0..20 {
        h.key(Key::ArrowLeft, ALT_SHIFT);
    }
    assert!((ratios(&h).0 - 0.1).abs() < 1e-4, "stops at 10%: {:?}", ratios(&h));
    // The left pane has no split above or below it: said so, nothing moved.
    h.app.win.toasts.clear();
    h.app.focus_pane(pane);
    h.key(Key::ArrowUp, ALT_SHIFT);
    assert!(h.app.win.toasts.iter().any(|t| t.text.contains("no pane above or below")), "said: {:?}", h.app.win.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    // Other keys, set in Keyboard shortcuts (settings "keys").
    h.app.model.settings.keys.insert("resize_right".into(), crate::app::KeyList::Keys(vec!["Ctrl+Alt+L".into()]));
    h.app.rebuild_keys();
    h.key(Key::L, Modifiers { alt: true, ctrl: true, shift: false, mac_cmd: false, command: true });
    assert!((ratios(&h).0 - 0.15).abs() < 1e-4, "the new key moves it: {:?}", ratios(&h));
    // Kept with the session.
    h.restart();
    assert!((ratios(&h).0 - 0.15).abs() < 1e-3, "after a restart: {:?}", ratios(&h));
}

/// "Python on remote hosts…": the list of Pythons tried there, edited a
/// line each; saved, it is what the agent's command carries; Defaults
/// brings back the built-in list.
#[test]
fn the_pythons_tried_on_remote_hosts_can_be_listed() {
    let mut h = Harness::new(json!({}));
    assert_eq!(h.app.model.settings.remote_python, crate::host::DEFAULT_PYTHONS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    h.command("remote_python");
    h.frames(2);
    assert!(h.shows("Python on remote hosts"), "the window");
    assert!(h.shows("command -v python3"), "what to do when none is found");
    let text = h.app.model.python_window.clone().unwrap();
    assert!(text.starts_with("python3\npython\npy\n/usr/libexec/platform-python"), "{text}");
    h.app.model.python_window = Some("  /opt/py311/bin/python3.11\n\npython3 \n".into());
    h.frames(1);
    h.click(h.at("Save"));
    h.frames(2);
    assert_eq!(h.app.model.settings.remote_python, vec!["/opt/py311/bin/python3.11".to_string(), "python3".to_string()], "trimmed, empty lines out");
    assert!(h.app.model.python_window.is_none(), "closed");
    // As the agent's command carries it (the list itself is process-wide:
    // other tests' windows set theirs meanwhile).
    let b64 = crate::host::pythons_b64_of(&h.app.model.settings.remote_python);
    let list = String::from_utf8(base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64).unwrap()).unwrap();
    assert_eq!(list, "/opt/py311/bin/python3.11\npython3", "the agent tries these");
    let saved = std::fs::read_to_string(h.app.model.data.path("settings.json")).unwrap();
    assert!(saved.contains("/opt/py311/bin/python3.11"), "kept in settings.json");
    // Defaults.
    h.command("remote_python");
    h.frames(2);
    h.click(h.at("Defaults"));
    h.frames(1);
    h.click(h.at("Save"));
    h.frames(2);
    assert_eq!(h.app.model.settings.remote_python[0], "python3");
}

/// A remote host with no Python: its terminal works as ever; the panels
/// that need the agent say why they can't (no Python, what was tried,
/// what to do), and nothing waits for good.
#[test]
fn a_host_without_python_says_so_where_the_gui_needs_it() {
    let bash = "C:/Program Files/Git/bin/bash.exe";
    if !std::path::Path::new(bash).is_file() {
        return;
    }
    // The agent's side has a PATH with no Python on it (Git Bash has none).
    let prof = json!({"name": "nopy", "kind": "custom", "pty": [bash, "-c"], "agent": [bash, "-c", "export PATH=/usr/bin:/bin; eval \"$1\"", "x"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, prof], "sidebar": true, "follow_cwd": false}));
    h.app.new_tab("nopy", None);
    // (Each Python of the list is tried through Git Bash: slow on a busy
    // machine, 30 s were not always enough.)
    assert!(h.wait_for(120.0, |h| matches!(h.app.model.conns.get("nopy").map(|c| &c.status), Some(crate::host::ConnStatus::Failed(_)))), "the agent ends");
    h.frames(3);
    // The status bar: why, and the list's button.
    assert!(h.shows("agent offline: weft: no Python 3.6 or newer found on this host"), "the status bar says why");
    let said = |h: &Harness| h.texts.iter().any(|(t, _)| t.contains("no Python 3.6 or newer") && t.contains("command -v python3") && t.contains("Python on remote hosts") && t.contains("Tried: python3 python"));
    // Files: the whole reason, what to do.
    h.app.set_root("nopy", "/tmp");
    assert!(h.wait_for(10.0, said), "Files says why and what to do");
    // The editor: the same, not a file loading for good.
    h.app.open_file("nopy", "/etc/hosts", 1);
    assert!(h.wait_for(10.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| !f.loading)), "nothing waits for good");
    // The terminal works as ever: once its shell has shown a prompt, a
    // command runs. (Sent to it: the editor just opened has the keyboard.)
    let pane = h.app.model.panes.iter().find(|(_, p)| p.host == "nopy").map(|(id, _)| *id).unwrap();
    assert!(h.wait_for(60.0, |h| !h.app.model.panes[&pane].term.blocks.is_empty()), "the shell's prompt");
    h.app.model.panes.get_mut(&pane).unwrap().send(b"echo hello-$((40+2))\r");
    assert!(h.wait_for(30.0, |h| h.shows("hello-42")), "the terminal works");
    // The button opens the list. (The agent is tried once more after the
    // terminal's first prompt: it says the same again.)
    assert!(h.wait_for(120.0, |h| h.shows("python…")), "the button is back");
    h.click(h.at("python…"));
    h.frames(2);
    assert!(h.app.model.python_window.is_some(), "python… opens the list");
}

/// Connect keeps a new profile only once it has connected (its terminal
/// showed a prompt, or its agent came up): a try that never connected is
/// not a profile to be found again later (one made for -p 22008 was, and
/// the same address typed for port 22 went there). Until then it is used,
/// but neither it nor its tab is written to settings.
#[test]
fn connect_keeps_a_profile_once_it_connects() {
    let mut h = Harness::new(json!({}));
    // settings.json and state.json (the tabs) together.
    let on_disk = |h: &Harness| ["settings.json", "state.json"].iter().map(|f| std::fs::read_to_string(h.app.model.data.path(f)).unwrap_or_default()).collect::<Vec<_>>().join("
");
    let connect = |h: &mut Harness, target: &str| {
        h.app.win.connect = Some(crate::app::ConnectState { target: target.into(), split: false, password: String::new() });
        h.frames(2);
        // The button (the dialog's title says Connect too, above it).
        let button = h.texts.iter().filter(|(t, _)| t == "Connect").max_by(|a, b| a.1.center().y.total_cmp(&b.1.center().y)).map(|(_, r)| r.center()).unwrap();
        h.click(button);
        h.frames(3);
    };
    connect(&mut h, "u@h.invalid -p 2222");
    let name = "u@h.invalid:2222";
    let pane = h.app.model.panes.iter().find(|(_, p)| p.host == name).map(|(id, _)| *id).expect("its tab opened");
    assert_eq!(h.app.profile(name).pty_argv(None, false).iter().filter(|a| *a == "2222").count(), 1, "it is used: its port");
    assert!(!h.app.model.settings.profiles.iter().any(|p| p.name == name), "not kept yet");
    h.app.save_settings();
    assert!(!on_disk(&h).contains(name), "neither it nor its tab is in settings.json");
    // It connected: kept, and saved.
    h.app.model.panes.get_mut(&pane).unwrap().seen.1 = true;
    h.frames(2);
    assert!(h.app.model.settings.profiles.iter().any(|p| p.name == name), "kept once connected");
    assert!(h.app.model.trial_profiles.is_empty());
    assert!(on_disk(&h).contains(&format!("\"name\": \"{name}\"")), "in settings.json");
    // A try that never connects, its tab closed: never kept.
    connect(&mut h, "v@h.invalid");
    let other = h.app.model.panes.iter().find(|(_, p)| p.host == "v@h.invalid").map(|(id, _)| *id).expect("its tab");
    h.app.save_settings();
    let saved = on_disk(&h);
    assert!(!saved.contains("v@h.invalid"), "not in settings.json, nor its tab: {}", saved.lines().filter(|l| l.contains("h.invalid")).collect::<Vec<_>>().join(" | "));
    assert!(saved.contains(&format!("\"host\": \"{name}\"")), "the kept one's tab is");
    h.app.win.actions.push(crate::app::Action::ClosePane(other));
    h.frames(3);
    h.restart();
    assert!(!h.app.model.settings.profiles.iter().any(|p| p.name == "v@h.invalid"), "gone after a restart");
    assert!(h.app.model.settings.profiles.iter().any(|p| p.name == name), "the kept one stays");
    // A Host of ~/.ssh/config picked from the list is that name whole,
    // spaces and all; typed, text is split into a host and options.
    let host = h.app.connect_host("my board", true);
    let argv = h.app.profile(&host).pty_argv(None, false);
    assert!(argv.iter().any(|a| a == "my board") && !argv.iter().any(|a| a == "board"), "one argument for ssh: {argv:?}");
    assert!(!h.app.model.settings.profiles.iter().any(|p| p.name == "my board"), "kept only once it connects, too");
    let typed = h.app.connect_host("w@h.invalid -p 2200", false);
    assert_eq!(typed, "w@h.invalid:2200");
}

/// The password dialog: Enter in its field is Connect, as the button is
/// (it did nothing at all); the password is then the host's.
#[test]
fn enter_in_the_password_dialog_connects() {
    let mut h = Harness::new(json!({}));
    h.app.model.auth.prompt = Some(("t".into(), String::new()));
    h.frames(2);
    h.type_text("s3cret");
    h.frames(1);
    assert_eq!(h.app.model.auth.prompt.as_ref().map(|a| a.1.as_str()), Some("s3cret"), "typed into the field");
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.model.auth.prompt.is_none(), "the dialog closed");
    assert_eq!(h.app.model.auth.secrets.get("t").as_deref().map(|s| s.as_str()), Some("s3cret"), "the password is the host's");
}

/// The help in Korean or English: switched in its window, the choice kept
/// in the settings (the system's language before any is made).
#[test]
fn the_help_switches_between_korean_and_english() {
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": false}));
    h.app.win.help = Some(crate::app::HelpState { features: true, ..Default::default() });
    h.frames(3);
    h.click_text("English");
    h.frames(3);
    assert!(h.has("Command blocks") && !h.has("명령 블록"), "in English");
    assert_eq!(h.app.model.settings.help_language, "en");
    assert!(std::fs::read_to_string(h.app.model.data.path("settings.json")).unwrap().contains("\"help_language\": \"en\""), "kept");
    h.click_text("한국어");
    h.frames(3);
    assert!(h.has("명령 블록") && !h.has("Command blocks"), "in Korean");
    assert_eq!(h.app.model.settings.help_language, "ko");
}

/// ssh's host key question, asked of weft's askpass (a connection weft gave
/// a password to): shown in weft's window on every system (it was Windows'
/// message box, and a no elsewhere: the host could not be reached), its
/// answer ssh's. Not for a ticket weft did not give.
#[test]
fn a_host_key_question_is_asked_in_weft_s_window() {
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": false}));
    h.app.model.auth.answers_host_keys = true;
    let env: std::collections::HashMap<String, String> = weft_core::secret::ticket_env("pw").into_iter().collect();
    let port: u16 = env[weft_core::secret::PORT_VAR].parse().unwrap();
    let ticket = env[weft_core::secret::TICKET_VAR].clone();
    let prompt = "The authenticity of host 'box (10.0.0.9)' can't be established.\nED25519 key fingerprint is SHA256:abcDEF.\nAre you sure you want to continue connecting (yes/no/[fingerprint])?";
    for (button, want) in [("Trust and connect", true), ("Don't connect", false)] {
        let (t, p) = (ticket.clone(), prompt.to_string());
        let asked = std::thread::spawn(move || weft_core::secret::ask_host_key_at(port, &t, &p));
        assert!(h.wait_for(10.0, |h| h.shows("SHA256:abcDEF")), "the question in the window");
        h.click_text(button);
        h.frames(2);
        assert_eq!(asked.join().unwrap(), Some(want), "{button}: ssh's answer");
        assert!(!h.shows("SHA256:abcDEF"), "the dialog closed");
    }
    // A ticket weft did not give: no, and nothing asked.
    let asked = std::thread::spawn(move || weft_core::secret::ask_host_key_at(port, "not-a-ticket", "Are you sure (yes/no)?"));
    assert_eq!(asked.join().unwrap(), Some(false));
    h.frames(3);
    assert!(!h.shows("Trust this host"), "nothing shown for it");
}

/// After a start, a session's terminals of a host that wants a password
/// each wait at ssh's own prompt; the password given in the dialog (for
/// the agent) now starts those again with it, instead of each asking once
/// more. One that got in is left as it is.
#[test]
fn a_password_given_once_serves_the_waiting_terminals() {
    // A stand-in ssh: with weft's ticket (a password given) it is in;
    // without, it asks and waits (in Korean: a PAM's own words, told by
    // the question's shape).
    let script = "import os,sys,time\nif os.environ.get('WEFT_ASKPASS_TICKET'):\n    sys.stdout.write('logged-in\\r\\n')\nelse:\n    sys.stdout.write(\"u@h의 암호: \")\nsys.stdout.flush()\ntime.sleep(60)\n";
    let prof = json!({"name": "pw", "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", script], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, prof]}));
    let ids: Vec<usize> = (0..3).map(|_| h.app.spawn_pane("pw", None)).collect();
    h.app.new_tab("local", None);
    let shows = |h: &Harness, id: usize, what: &str| {
        let t = &h.app.model.panes[&id].term;
        t.lines_text(t.first_line(), t.end_line() + 1).contains(what)
    };
    // (Three programs starting at once: slow on a busy machine.)
    // Waiting at a question (its shape, not its words: any language).
    assert!(h.wait_for(90.0, |h| ids.iter().all(|&id| shows(h, id, "암호:") && h.app.model.panes[&id].term.at_prompt_question())), "each waits at the password prompt");
    // One of them got in (its shell showed a prompt): left alone.
    h.app.model.panes.get_mut(&ids[2]).unwrap().seen.1 = true;
    h.app.set_password("pw", "s3cret".into());
    h.frames(2);
    assert!(h.wait_for(90.0, |h| shows(h, ids[0], "logged-in") && shows(h, ids[1], "logged-in")), "the waiting ones started again with it");
    assert!(!shows(&h, ids[2], "logged-in"), "the one that got in was not started again");
}

/// More tabs than fit: "12 tabs ▾" opens every tab in a list (as the
/// editor's Tabs list): a row switches to its tab and brings it into view,
/// the box narrows the list, Enter takes the first shown, × closes one.
/// All fitting, the count is there too, and opens it.
#[test]
fn the_tab_count_lists_every_tab() {
    let mut h = Harness::new(json!({"profiles": [crate::testkit::idle_profile("local")], "session": [{"t": "Pane", "host": "local", "cwd": null}]}));
    h.size = egui::vec2(700.0, 500.0);
    h.frames(2);
    for _ in 0..11 {
        h.command("new_tab");
    }
    h.frames(6);
    assert_eq!(h.app.win.active_tab, 11, "the last one opened");
    // The list's rows: "local" drawn under the count, above the status bar.
    // (Its button: the count.)
    let button = |h: &Harness| h.find(" tabs ▾");
    let rows = |h: &Harness| -> Vec<egui::Rect> {
        let Some(at) = button(h) else { return Vec::new() };
        // (Not a pane's title bar: its title is "local" too.)
        let header = |r: &egui::Rect| h.app.win.pane_rects.iter().any(|(_, p)| r.top() < p.top() + 24.0 && (r.left() - p.left() - 28.0).abs() < 1.0);
        let mut v: Vec<egui::Rect> = h.texts.iter().filter(|(t, r)| t == "local" && r.top() > at.bottom() && r.top() < h.size.y - 40.0 && !header(r)).map(|(_, r)| *r).collect();
        v.sort_by(|a, b| a.top().total_cmp(&b.top()));
        v
    };
    // (The test host's agent ends at once: weft asks for a password. Not now.)
    let open = |h: &mut Harness| {
        if h.has("Not now") {
            h.click_text("Not now");
        }
        h.click_text(" tabs ▾");
        h.frames(2);
    };
    open(&mut h);
    assert_eq!(rows(&h).len(), 12, "every tab in the list");
    // The first row: that tab, in view (none hidden to its left).
    let first = rows(&h)[0];
    h.click(first.center());
    assert!(h.wait_for(5.0, |h| h.app.win.active_tab == 0 && h.shows("‹ 0")), "switched to the first, brought into view");
    assert!(rows(&h).is_empty(), "the list closed");
    // Narrowed to nothing; Enter on a match switches.
    open(&mut h);
    h.type_text("zzz");
    h.frames(2);
    assert!(h.shows("no tab matches"), "nothing matches");
    for _ in 0..3 {
        h.key(Key::Backspace, Modifiers::NONE);
    }
    h.type_text("loc");
    h.frames(2);
    assert_eq!(rows(&h).len(), 12, "all match");
    h.app.win.active_tab = 5;
    h.frames(1);
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| h.app.win.active_tab == 0), "Enter: the first shown");
    // Down and Up choose, Enter takes the one chosen.
    open(&mut h);
    h.key(Key::ArrowDown, Modifiers::NONE);
    h.key(Key::ArrowDown, Modifiers::NONE);
    h.key(Key::ArrowDown, Modifiers::NONE);
    h.key(Key::ArrowUp, Modifiers::NONE);
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| h.app.win.active_tab == 2), "the third, chosen by keys");
    // Opened again: from the first row, not where it was left.
    open(&mut h);
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| h.app.win.active_tab == 0), "from the first row again");
    // × closes a tab, the list stays open. (The last row: after the search
    // above showed none, the list was left that short, the rows below cut
    // off.)
    open(&mut h);
    // (The list is 360 wide, a row's title 22 into it, its × 12 from its end.)
    let row = *rows(&h).last().unwrap();
    h.hover(row.center());
    assert_eq!(h.ctx.layer_id_at(row.center()).map(|l| l.order), Some(egui::Order::Foreground), "the last row is in the list, not cut off");
    h.click(egui::pos2(row.left() - 22.0 + 360.0 - 12.0, row.center().y));
    assert!(h.wait_for(5.0, |h| h.app.win.tabs.len() == 11), "closed one");
    h.frames(2);
    assert_eq!(rows(&h).len(), 11, "the list stays open, one less");
    // All fit (a wider window): the count still (no arrows), the list
    // open as it was; the count closes and opens it, a row switches as
    // before.
    h.size = egui::vec2(1600.0, 500.0);
    h.frames(4);
    let pick = button(&h);
    assert!(h.shows("11 tabs ▾") && !h.shows("‹ ") && rows(&h).len() == 11, "all fit: the count, the list as it was");
    h.click(pick.unwrap().center());
    h.frames(2);
    assert!(rows(&h).is_empty(), "the count: the list closed");
    h.click(pick.unwrap().center());
    h.frames(2);
    let r = rows(&h);
    assert_eq!(r.len(), 11, "the count: every tab in the list");
    h.click(r[3].center());
    assert!(h.wait_for(5.0, |h| h.app.win.active_tab == 3 && rows(h).is_empty()), "switched to the fourth, the list closed");
    // After + and connect (two 22-wide buttons past the tabs), where the
    // count is too.
    let pick = button(&h).unwrap();
    let plus = h.icons.iter().find(|(t, _)| t.starts_with("new tab on the same host")).map(|(_, r)| *r).unwrap();
    let tabs_end = h.texts.iter().filter(|(t, r)| t == "local" && r.top() < 30.0).map(|(_, r)| r.right()).fold(0.0, f32::max);
    assert!(plus.left() > tabs_end && pick.left() > plus.right() + 22.0, "the count after the tabs, + and connect: {tabs_end} {plus:?} {pick:?}");
    // Its keys open it; overflowing with it open: the count, the list
    // open still; Esc closes it.
    h.key(Key::A, CTRL_SHIFT);
    h.frames(2);
    assert_eq!(rows(&h).len(), 11, "Ctrl+Shift+A: the list");
    h.size = egui::vec2(700.0, 500.0);
    h.frames(4);
    assert!(h.shows("11 tabs ▾") && rows(&h).len() == 11, "overflowing with it open: the count, the list as it was");
    let (strip, count) = (h.app.win.tabbar.strip.unwrap().0, h.find(" tabs ▾").unwrap());
    assert!(count.left() > strip.right() + 34.0 + 44.0, "the count after the › arrow, + and connect: {strip:?} {count:?}");
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(rows(&h).is_empty(), "Esc: the list closed");
    // In focus mode (no tab bar) its keys do nothing, nor once it is left.
    h.command("focus_mode");
    h.frames(2);
    h.key(Key::A, CTRL_SHIFT);
    h.frames(2);
    h.command("focus_mode");
    h.frames(3);
    assert!(h.shows("11 tabs ▾") && rows(&h).is_empty(), "focus mode: no list, not later either");
}

/// More tabs than fit: how many are out of sight on each side (‹ 3, 5 ›)
/// and how many there are in all; an arrow brings the next one into view
/// without switching to it. With room for all, none of it.
#[test]
fn hidden_tabs_are_counted_each_side() {
    let mut h = Harness::new(json!({"profiles": [crate::testkit::idle_profile("local")], "session": [{"t": "Pane", "host": "local", "cwd": null}, {"t": "Pane", "host": "local", "cwd": null}]}));
    h.size = egui::vec2(900.0, 500.0);
    h.frames(4);
    assert!(!h.texts.iter().any(|(t, _)| t.ends_with(" tabs") || t.starts_with("‹ ")), "two tabs fit: nothing more");
    for _ in 0..10 {
        h.command("new_tab");
    }
    h.size = egui::vec2(700.0, 500.0);
    h.frames(6);
    let count = |h: &Harness, pre: &str| -> Option<usize> {
        h.texts.iter().find_map(|(t, r)| (r.top() < 40.0).then(|| t.strip_prefix(pre).or_else(|| t.strip_suffix(pre))).flatten().and_then(|n| n.trim().parse().ok()))
    };
    assert!(h.shows("12 tabs"), "how many in all");
    let (left, right) = (count(&h, "‹ ").unwrap(), count(&h, " ›").unwrap());
    assert!(left > 0 && left + right < 12, "the active one in view, others out of sight: {left} on the left, {right} on the right");
    let active = h.app.win.active_tab;
    // What the strip draws is cut only on the right (before the buttons):
    // cut to the row's height too, its scroll bar, under the tabs, was a
    // line high, hardly seen or held.
    let strip = h.app.win.tabbar.strip.unwrap().0;
    let clip = h.text_clips().into_iter().find(|(t, _)| t == "12 tabs ▾").map(|(_, c)| c).unwrap();
    assert!(clip.bottom() >= strip.bottom() && clip.top() <= strip.top(), "the strip's clip {clip:?} holds all of it {strip:?}");
    // The left arrow brings the next one in, one at a time.
    let at = h.texts.iter().find(|(t, r)| t.starts_with("‹ ") && r.top() < 40.0).map(|(_, r)| r.center()).unwrap();
    h.click(at);
    // (The strip scrolls there smoothly, over a few frames.)
    assert!(h.wait_for(5.0, |h| count(h, "‹ ").is_some_and(|l| l < left)), "it scrolls");
    let (l2, r2) = (count(&h, "‹ ").unwrap(), count(&h, " ›").unwrap());
    assert!(l2 < left && r2 > 0, "one more in view on the left: {l2} / {r2} (was {left} / {right})");
    assert_eq!(h.app.win.active_tab, active, "the tab in use stays the same");
    for _ in 0..20 {
        let Some(at) = h.texts.iter().find(|(t, r)| t.starts_with("‹ ") && r.top() < 40.0).map(|(_, r)| r.center()) else { break };
        let before = count(&h, "‹ ");
        if before == Some(0) {
            break;
        }
        h.click(at);
        h.wait_for(5.0, |h| count(h, "‹ ") != before);
    }
    assert_eq!(count(&h, "‹ "), Some(0), "at the first tab");
    let r_end = count(&h, " ›").unwrap();
    assert!(r_end > 0 && r_end < 12, "the rest on the right: {r_end}");
    // And to the right again.
    let at = h.texts.iter().find(|(t, r)| t.ends_with(" ›") && r.top() < 40.0).map(|(_, r)| r.center()).unwrap();
    h.click(at);
    assert!(h.wait_for(5.0, |h| count(h, " ›").is_some_and(|r| r < r_end)), "one more in view on the right");
    // The strip comes to rest on a tab's edge, by the arrows or a wheel
    // turned any amount: no tab cut in two at either end (one was, its dot
    // gone).
    let whole = |h: &Harness| {
        let (start, y) = h.texts.iter().find(|(t, r)| t.starts_with("‹ ") && r.top() < 40.0).map(|(_, r)| (r.right(), r.center().y)).unwrap();
        let end = h.texts.iter().find(|(t, r)| t.ends_with(" ›") && r.top() < 40.0).map(|(_, r)| r.left()).unwrap();
        // The titles drawn in the strip (those scrolled away are drawn
        // too, clipped out of sight; the pane's title bar below is not).
        let titles: Vec<f32> = h.texts.iter().filter(|(t, r)| t == "local" && (r.center().y - y).abs() < 6.0 && r.right() > start && r.left() < end).map(|(_, r)| r.left()).collect();
        let first = titles.iter().cloned().fold(f32::INFINITY, f32::min);
        let last = titles.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        // A tab's title is 22 px into it; each tab is 90 wide, 2 apart.
        let ok = !titles.is_empty() && first - 22.0 >= start - 0.5 && last - 22.0 + 90.0 <= end + 0.5 && titles.iter().all(|x| ((x - first) / 92.0 - ((x - first) / 92.0).round()).abs() < 0.02);
        if !ok {
            eprintln!("strip {start}..{end}: tabs from {:?}", titles.iter().map(|x| x - 22.0).collect::<Vec<_>>());
        }
        ok
    };
    assert!(whole(&h), "after the arrows");
    // Over the strip (between the arrows; a title scrolled away is drawn
    // there too, out of sight).
    let mid = {
        let start = h.texts.iter().find(|(t, r)| t.starts_with("‹ ") && r.top() < 40.0).map(|(_, r)| r.right()).unwrap();
        let end = h.texts.iter().find(|(t, r)| t.ends_with(" ›") && r.top() < 40.0).map(|(_, r)| r.left()).unwrap();
        let y = h.texts.iter().find(|(t, r)| t == "local" && r.top() < 30.0).map(|(_, r)| r.center().y).unwrap();
        egui::pos2((start + end) / 2.0, y)
    };
    // The wheel: a notch moves it one tab (it moved less than half of
    // one, and resting on a tab's edge put it back); small turns add up.
    let counts = |h: &Harness| (count(h, "‹ ").unwrap(), count(h, " ›").unwrap());
    let (l0, r0) = counts(&h);
    assert!(r0 >= 2, "room to the right: {l0} / {r0}");
    h.wheel(mid, -1.0, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| counts(h) == (l0 + 1, r0 - 1) && whole(h)), "a notch down: one tab right: {:?}", counts(&h));
    h.wheel(mid, -1.0, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| counts(h) == (l0 + 2, r0 - 2) && whole(h)), "and another: {:?}", counts(&h));
    h.wheel(mid, 1.0, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| counts(h) == (l0 + 1, r0 - 1) && whole(h)), "a notch up: one tab back: {:?}", counts(&h));
    h.wheel(mid, 0.3, Modifiers::NONE);
    h.frames(3);
    assert_eq!(counts(&h), (l0 + 1, r0 - 1), "a small turn alone: not yet");
    h.wheel(mid, 0.3, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| counts(h) == (l0, r0) && whole(h)), "small turns add up to a tab: {:?}", counts(&h));
    // At the strip's bottom, over its scroll bar (the 6 points under the
    // tabs), too: there egui scrolled it less than a tab and it went back,
    // only shaking.
    let tab_bottom = h.texts.iter().find(|(t, r)| t == "local" && r.top() < 30.0).map(|(_, r)| r.bottom()).unwrap();
    for dy in [2.0, 4.0, 5.5] {
        let low = egui::pos2(mid.x, tab_bottom + dy);
        let before = counts(&h);
        h.wheel(low, -1.0, Modifiers::NONE);
        assert!(h.wait_for(5.0, |h| counts(h) == (before.0 + 1, before.1 - 1) && whole(h)), "a notch {dy} below the titles: one tab: {:?} (was {before:?})", counts(&h));
    }
}

/// "Graphics backend…": auto (the system's steadiest), wgpu or OpenGL,
/// saved in settings.json ("renderer") and so used at every start; auto
/// is no value at all.
#[test]
fn the_graphics_backend_is_chosen_and_kept() {
    let mut h = Harness::new(json!({}));
    h.app.model.graphics = "wgpu Dx12: Some GPU".into();
    h.command("graphics_backend");
    h.frames(2);
    assert!(h.shows("Graphics backend") && h.shows("Now: wgpu Dx12: Some GPU"), "the window, and what draws now");
    assert!(h.shows("auto: the steadiest here"));
    // The button itself (on Linux auto's label says OpenGL too).
    h.click(h.at_exact("OpenGL"));
    h.frames(1);
    h.click(h.at("Save"));
    h.frames(2);
    assert!(h.app.model.graphics_window.is_none(), "closed");
    assert_eq!(h.app.model.settings.renderer, "opengl");
    let saved = std::fs::read_to_string(h.app.model.data.path("settings.json")).unwrap();
    assert_eq!(crate::renderer_setting(&saved).as_deref(), Some("opengl"), "in settings.json, read so as the next start begins");
    h.restart();
    assert_eq!(h.app.model.settings.renderer, "opengl", "kept after a restart");
    // Back to auto: no value.
    h.command("graphics_backend");
    h.frames(2);
    h.click(h.at("auto: the steadiest here"));
    h.frames(1);
    h.click(h.at("Save"));
    h.frames(2);
    assert_eq!(h.app.model.settings.renderer, "");
    let saved = std::fs::read_to_string(h.app.model.data.path("settings.json")).unwrap();
    assert_eq!(crate::renderer_setting(&saved).as_deref(), Some(""));
}

/// A terminal's first lines stay in sight (issue #4, macOS: the first
/// line hidden under the tab bar). A new size is taken once it has held
/// for a moment; until then the text was fitted from its bottom, so a
/// terminal taller than the pane showed its last rows (blank ones below
/// the cursor) and not its first, and a height that moved every frame (a
/// Mac's layout by half pixels) kept it so. As on the report, a remote
/// shell's two lines and ssh's "Connection to … closed.", then the end; at
/// scale 1 and 2 and heights a pixel apart, just after each change, after
/// it is taken, and while it moves every frame: every line whole, from the
/// text area's top down.
#[test]
fn a_terminals_first_line_is_in_sight() {
    // (It says weft's command ran there first: no other shell is tried.)
    let said = "import sys\nsys.stdout.write('\\x1b]7777;{\"t\":\"sh\"}\\x07')\nsys.stdout.write(\"'exec' is not recognized as an internal or external command,\\r\\noperable program or batch file.\\r\\nConnection to 10.0.0.1 closed.\\r\\n\")\nsys.stdout.flush()\n";
    let srv = json!({"name": "srv", "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", said], "agent": [crate::testkit::py(), "-c", "0"]});
    let lines = ["'exec' is not recognized", "operable program", "Connection to 10.0.0.1 closed."];
    let in_sight = |h: &Harness, pane: usize, when: &str| {
        let top = h.app.model.panes[&pane].text_top;
        for line in lines {
            let r = h.find(line).unwrap_or_else(|| panic!("{when}: {line:?} not drawn: {}", h.save_shot("first-line").display()));
            assert!(r.top() >= top - 0.5, "{when}: {line:?} at {} above the text's top {top}", r.top());
        }
    };
    for scale in [1.0_f32, 2.0] {
        let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, srv.clone()], "sidebar": true, "follow_cwd": false}));
        // The display's scale (a zoom set here was undone by the app's own).
        h.native_scale = scale;
        h.frames(2);
        assert_eq!(h.ctx.pixels_per_point(), scale, "drawn at that scale");
        h.app.new_tab("srv", None);
        let pane = h.app.active_pane_id().unwrap();
        // (90 s: a busy CI Mac took more than 30 to start Python and end.)
        assert!(h.wait_for(90.0, |h| h.app.model.panes[&pane].exited && h.shows("Connection to 10.0.0.1 closed.")), "ended");
        for height in (560..580).rev() {
            h.size = egui::vec2(1200.0, height as f32);
            h.frames(2);
            in_sight(&h, pane, &format!("scale {scale}, height {height}, just changed"));
            std::thread::sleep(std::time::Duration::from_millis(150));
            h.frames(2);
            in_sight(&h, pane, &format!("scale {scale}, height {height}, taken"));
        }
        // Back and forth by a row's height, every frame: never taken.
        for i in 0..20 {
            h.size = egui::vec2(1200.0, if i % 2 == 0 { 700.0 } else { 520.0 });
            h.frames(1);
            in_sight(&h, pane, &format!("scale {scale}, moving ({i})"));
        }
    }
}

/// A host that runs its own command whatever is asked (a ForceCommand's
/// tmux, a bastion's menu), used and left as it ends (code 0): weft's
/// command never ran there, but it was a session, not a refusal. It is not
/// started again as Windows' (it reconnected, and the host was saved as
/// "Other" the next time); a refusal ends at once, a password at most, and
/// one that ends with 0 says 'exec' (Windows').
#[test]
fn a_host_with_its_own_command_is_left_as_it_ends() {
    let menu = "import sys\nsys.stdout.write('menu> ')\nsys.stdout.flush()\nfor line in sys.stdin:\n    if line.strip() == 'quit':\n        sys.exit(0)\n    sys.stdout.write('you chose ' + line.strip() + '\\r\\nmenu> ')\n    sys.stdout.flush()\n";
    let host = json!({"name": "bastion", "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", menu], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, host], "sidebar": false, "follow_cwd": false}));
    h.app.new_tab("bastion", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(30.0, |h| h.shows("menu>")), "its menu");
    h.app.model.panes.get_mut(&pane).unwrap().send(b"servers\r");
    assert!(h.wait_for(10.0, |h| h.shows("you chose servers")));
    h.app.model.panes.get_mut(&pane).unwrap().send(b"quit\r");
    assert!(h.wait_for(10.0, |h| h.app.model.panes[&pane].exited), "it ended");
    // Past the moment an end is judged in.
    std::thread::sleep(std::time::Duration::from_millis(900));
    h.frames(5);
    assert!(h.app.model.panes[&pane].exited, "not started again");
    assert_eq!(h.app.profile("bastion").remote_shell(), crate::host::RemoteShell::Posix, "the host is as it was");
    assert!(!h.shows("trying Windows"), "nothing tried");
    // Left with one line at once, and a host that only says something and
    // ends with 0 (`ForceCommand echo …`): ended as they do too (only a
    // refusal that says 'exec', Windows', moves on with 0).
    let note = "import sys\nsys.stdout.write('use port 2222\\r\\n')\nsys.stdout.flush()\n";
    // A menu whose output names exec in quotes (`"exec": {`, kubectl's
    // JSON): the session's own, not a refusal.
    let pods = "import sys\nsys.stdout.write('menu> ')\nsys.stdout.flush()\nfor line in sys.stdin:\n    if line.strip() == 'quit':\n        sys.exit(0)\n    sys.stdout.write('{\"exec\": {\"command\": [\"sh\"]}}\\r\\nmenu> ')\n    sys.stdout.flush()\n";
    // A menu left with one line that ends with 1: a menu was seen, so no
    // refusal (it was judged one: "at once, one line").
    let menu_err = menu.replace("sys.exit(0)", "sys.exit(1)");
    // And one whose menu asks with a colon (a question, but not a sign-in's).
    // It says goodbye on a line of its own: nothing after the answer looks
    // like a prompt, and only its echoed answer tells it was a menu.
    let menu_asks = menu_err.replace("menu> ", "Select from the menu: ").replace("sys.exit(1)", "sys.stdout.write('\\r\\nbye\\r\\n'); sys.stdout.flush(); sys.exit(1)");
    for (name, script, lines) in [("menu1", menu, &[&b"quit\r"[..]][..]), ("note", note, &[][..]), ("pods", pods, &[&b"get\r"[..], b"get\r", b"quit\r"][..]), ("menuerr", menu_err.as_str(), &[&b"quit\r"[..]][..]), ("menuasks", menu_asks.as_str(), &[&b"quit\r"[..]][..])] {
        let host = json!({"name": name, "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", script], "agent": [crate::testkit::py(), "-c", "0"]});
        h.app.model.settings.profiles.push(serde_json::from_value(host).unwrap());
        h.app.new_tab(name, None);
        let pane = h.app.active_pane_id().unwrap();
        for line in lines {
            assert!(h.wait_for(30.0, |h| h.shows("menu>") || h.shows("the menu:")), "{name}: its menu");
            // As a person answers: after a look at it, the answer, then
            // Enter once it is seen (the answer echoed is what tells a menu
            // from a password's question).
            h.wait_for(0.5, |_| false);
            let (answer, enter) = line.split_at(line.len() - 1);
            h.app.model.panes.get_mut(&pane).unwrap().send(answer);
            h.wait_for(0.5, |_| false);
            h.app.model.panes.get_mut(&pane).unwrap().send(enter);
            // Its answer was on the screen as Enter went: a menu's question
            // (asked with a colon, so no prompt was taken for one before).
            if name == "menuasks" {
                assert!(h.app.model.panes[&pane].menu_seen, "{name}: the answer echoed tells a menu");
            }
        }
        assert!(h.wait_for(10.0, |h| h.app.model.panes[&pane].exited), "{name}: it ended");
        std::thread::sleep(std::time::Duration::from_millis(900));
        h.frames(5);
        assert!(h.app.model.panes[&pane].exited, "{name}: not started again");
        // (Failed once in a loaded run, not again in 8 under load: what the
        // terminal showed tells whether the stand-in itself failed.)
        assert_eq!(
            h.app.profile(name).remote_shell(),
            crate::host::RemoteShell::Posix,
            "{name}: the host is as it was; it showed {:?}",
            h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1)
        );
    }
}

/// Copy mode's cursor on the blank rows at the bottom while the pane is
/// made shorter (the new size not taken yet): the rows shown leave out
/// blank ones below the terminal's cursor, and copy mode's scroll counted
/// on its row being among them (it overflowed: a panic, or "18446744…
/// lines below"). Its row stays in sight, the scroll stays in range.
#[test]
fn copy_mode_at_the_bottom_while_the_pane_shrinks() {
    let said = "import sys, time\nsys.stdout.write('\\x1b]7777;{\"t\":\"sh\"}\\x07top line\\r\\n$ ')\nsys.stdout.flush()\ntime.sleep(600)\n";
    let host = json!({"name": "cm", "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", said], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, host], "sidebar": false, "follow_cwd": false}));
    h.app.new_tab("cm", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(30.0, |h| h.shows("top line")), "started");
    h.command("copy_mode");
    // To the last row of the screen: blank, below the terminal's cursor.
    h.key(egui::Key::G, egui::Modifiers::SHIFT);
    h.frames(2);
    let last = h.app.model.panes[&pane].term.end_line() - 1;
    assert_eq!(h.app.model.panes[&pane].copy.map(|c| c.cur.0), Some(last), "on the last row");
    for height in [700.0, 500.0, 360.0] {
        h.size = egui::vec2(1200.0, height);
        h.frames(2);
        let p = &h.app.model.panes[&pane];
        assert!(p.scroll < 1000, "height {height}: scroll {}", p.scroll);
        assert!(!h.texts.iter().any(|(t, _)| t.contains("lines below") && t.len() > 30), "height {height}: a scroll out of range");
    }
}

/// The first line, whatever the layout: a terminal whose text fits shows
/// its first line whole as the first row of its text area, in every pane.
/// A shell still at its prompt and one that has ended; at scale 1, 1.5 and
/// 2; with the side panel and without, split right and down (a header over
/// each pane), in focus mode, with the font a size larger and smaller, and
/// after each change has been taken.
#[test]
fn the_first_line_shows_in_every_layout() {
    const FIRST: &str = "FIRST-LINE-OF-IT";
    let script = |stay: bool| {
        format!(
            "import sys, time\nsys.stdout.write('\\x1b]7777;{{\"t\":\"sh\"}}\\x07{FIRST} one\\r\\nsecond line\\r\\n')\nsys.stdout.write('$ ' if {} else 'Connection to 10.0.0.1 closed.\\r\\n')\nsys.stdout.flush()\n{}",
            if stay { "True" } else { "False" },
            if stay { "time.sleep(600)\n" } else { "" }
        )
    };
    let host = |name: &str, stay: bool| json!({"name": name, "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", script(stay)], "agent": [crate::testkit::py(), "-c", "0"]});
    // Each pane's first row holds the first line, whole.
    // Looked at just after the change (its size not taken yet) and once it
    // has been taken.
    let check = |h: &mut Harness, when: &str| {
        for pass in ["just changed", "taken"] {
            if pass == "just changed" {
                h.frames(1);
            } else {
                std::thread::sleep(std::time::Duration::from_millis(150));
                h.frames(3);
            }
            let mut ids: Vec<usize> = Vec::new();
            h.app.win.tabs[h.app.win.active_tab].root.leaves(&mut ids);
            let tops: Vec<f32> = ids.iter().filter_map(|id| h.app.model.panes.get(id)).map(|p| p.text_top).collect();
            let firsts: Vec<egui::Rect> = h.texts.iter().filter(|(t, _)| t.contains(FIRST)).map(|(_, r)| *r).collect();
            assert_eq!(firsts.len(), tops.len(), "{when} ({pass}): the first line in each of the {} panes: {}", tops.len(), h.save_shot("first-line-layout").display());
            for r in &firsts {
                assert!(tops.iter().any(|t| r.top() > *t - 0.5 && r.top() - t < 2.0), "{when} ({pass}): the first line at {} is not a pane's first row {tops:?}: {}", r.top(), h.save_shot("first-line-layout").display());
            }
        }
    };
    for stay in [true, false] {
        for scale in [1.0_f32, 1.5, 2.0] {
            let name = if stay { "live" } else { "ended" };
            let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, host(name, stay)], "sidebar": true, "follow_cwd": false}));
            h.native_scale = scale;
            h.frames(2);
            assert_eq!(h.ctx.pixels_per_point(), scale, "drawn at that scale");
            h.app.new_tab(name, None);
            let pane = h.app.active_pane_id().unwrap();
            assert!(h.wait_for(30.0, |h| h.shows(FIRST) && (stay || h.app.model.panes[&pane].exited)), "{name}: started");
            let at = |what: &str| format!("{name}, scale {scale}: {what}");
            check(&mut h, &at("as opened"));
            h.command("side_panel");
            check(&mut h, &at("side panel off"));
            h.command("side_panel");
            check(&mut h, &at("side panel on"));
            let size = h.app.model.settings.font_size;
            for f in [size + 3.0, size - 2.0, size] {
                h.app.model.settings.font_size = f;
                check(&mut h, &at(&format!("font {f}")));
            }
            h.command("split_right");
            assert!(h.wait_for(30.0, |h| h.texts.iter().filter(|(t, _)| t.contains(FIRST)).count() == 2 && (stay || h.app.model.panes.values().all(|p| p.exited))), "{}", at("split right"));
            check(&mut h, &at("split right"));
            h.command("split_down");
            assert!(h.wait_for(30.0, |h| h.texts.iter().filter(|(t, _)| t.contains(FIRST)).count() == 3 && (stay || h.app.model.panes.values().all(|p| p.exited))), "{}", at("split down"));
            check(&mut h, &at("split down"));
            h.command("focus_mode");
            check(&mut h, &at("focus mode"));
            h.command("focus_mode");
            check(&mut h, &at("focus mode left"));
        }
    }
}

/// Windows' OpenSSH ends a session that has a terminal with code 0
/// whatever ran in it (seen with a real one: `ssh -tt host "exit 3"` is 0),
/// so cmd's refusal of weft's POSIX command looked like a shell that had
/// run and ended well, and nothing more was tried (issue #3, macOS to a
/// Windows server: "'exec' is not recognized", connection closed). The
/// POSIX command says so first thing where it runs; it did not:
/// PowerShell next. In English and in German (whose cmd quotes the name
/// with "…": a refusal ended with 0 was taken for a session that ended).
#[test]
#[cfg(windows)]
fn a_windows_hosts_refusal_ended_with_0_still_moves_on() {
    let Some(_) = crate::host::which("python.exe").filter(|p| !p.display().to_string().contains("WindowsApps")) else { return };
    // cmd's words in English and in German (the name in "…", not '…').
    let said = ["'exec' is not recognized as an internal or external command,\r\noperable program or batch file.\r\n", "Der Befehl \"exec\" ist entweder falsch geschrieben oder\r\nkonnte nicht gefunden werden.\r\n"];
    for (i, words) in said.into_iter().enumerate() {
        let file = std::env::temp_dir().join(format!("weft-refusal-{}-{i}.txt", std::process::id()));
        std::fs::write(&file, words).unwrap();
        let conpty = format!(
            "import sys, subprocess, time\nc = sys.argv[1] if len(sys.argv) > 1 else ''\nif c.startswith('exec '):\n    sys.stdout.write(open(r'{}', encoding='utf-8').read())\n    sys.stdout.flush()\n    time.sleep(0.5)\n    sys.exit(0)\nsys.exit(subprocess.run(['cmd', '/c', c]).returncode)\n",
            file.display()
        );
        let host = json!({"name": "conwin", "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", conpty], "agent": ["cmd", "/c"]});
        let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, host], "remote_python": [crate::testkit::py()], "sidebar": true, "follow_cwd": false}));
        h.app.new_tab("conwin", None);
        let pane = h.app.active_pane_id().unwrap();
        assert!(
            h.wait_for(90.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.shell_pid.is_some() && p.seen.1)),
            "{words}: PowerShell, after the refusal: {:?} {:?}",
            h.app.profile("conwin").remote_shell(),
            h.app.model.panes.get(&pane).map(|p| p.term.lines_text(p.term.first_line(), p.term.end_line() + 1))
        );
        assert_eq!(h.app.profile("conwin").remote_shell(), crate::host::RemoteShell::Windows, "{words}: found and kept");
        // weft's own run there with something left on the line: emptied
        // (Esc, PowerShell's own key, where weft's key is not bound: no
        // PSReadLine; Ctrl-U does nothing there). Esc and its wait are what
        // is tried here: weft's key is in a_run_empties_the_line_in_*.
        if i == 0 {
            assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.at_prompt() && h.app.model.panes[&pane].clear_key), "at PowerShell's prompt, weft's key bound");
            h.app.model.panes.get_mut(&pane).unwrap().clear_key = false;
            h.app.model.panes.get_mut(&pane).unwrap().send(b"junk");
            h.wait_for(1.0, |_| false);
            h.app.run_in_pane(pane, "echo weft-ran-remote");
            // A second run before the first's command went (it waits after
            // the Esc): refused, not put in the first's place.
            h.app.run_in_pane(pane, "echo weft-lost");
            h.frames(2);
            assert!(h.shows("pane is busy"), "the second run refused");
            assert!(
                h.wait_for(30.0, |h| h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1).lines().any(|l| l.trim() == "weft-ran-remote")),
                "the line emptied first: {:?}",
                h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1)
            );
            assert!(!h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1).contains("weft-lost"), "the refused one did not run");
            // A key typed while a run's command waits: after the command,
            // not before it.
            assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.at_prompt()), "at the prompt again");
            h.app.run_in_pane(pane, "echo weft-third");
            h.app.model.panes.get_mut(&pane).unwrap().send(b"x");
            assert!(
                h.wait_for(30.0, |h| h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1).lines().any(|l| l.trim() == "weft-third")),
                "the command whole, the key after it: {:?}",
                h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1)
            );
            // Ctrl-C while a run's command waits: it does not run.
            h.app.model.panes.get_mut(&pane).unwrap().send(b"\x1b");
            assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.at_prompt()), "at the prompt again");
            h.app.run_in_pane(pane, "echo weft-cancelled");
            h.app.model.panes.get_mut(&pane).unwrap().send(b"\x03");
            h.wait_for(2.0, |_| false);
            assert!(
                !h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1).lines().any(|l| l.trim() == "weft-cancelled"),
                "cancelled with Ctrl-C"
            );
        }
        let _ = std::fs::remove_file(&file);
    }
}

/// The same refusal after a password and a one-time code (two lines typed:
/// more than "at once, a password at most" allows), as Windows' OpenSSH
/// sends it: cmd names `exec` in quotes (its language's), and that
/// tells a refusal whatever was typed before. (Its console's
/// win32-input-mode request does not: this PC's console makes one for
/// every terminal on Windows.)
#[test]
#[cfg(windows)]
fn a_windows_hosts_refusal_after_a_password_and_a_code_still_moves_on() {
    let Some(_) = crate::host::which("python.exe").filter(|p| !p.display().to_string().contains("WindowsApps")) else { return };
    let conpty = "import sys, subprocess, time\nc = sys.argv[1] if len(sys.argv) > 1 else ''\nif c.startswith('exec '):\n    for q in ['Are you sure you want to continue connecting (yes/no/[fingerprint])? ', '\\r\\nPassword: ', '\\r\\nPermission denied, please try again.\\r\\nPassword: ', '\\r\\nVerification code: ']:\n        sys.stdout.write(q)\n        sys.stdout.flush()\n        sys.stdin.readline()\n    sys.stdout.write(\"\\x1b[?9001h\\x1b[?1004h\\x1b[?25l\\x1b[2J\\x1b[m\\x1b[H'exec' is not recognized as an internal or external command,\\r\\noperable program or batch file.\\r\\n\")\n    sys.stdout.flush()\n    time.sleep(0.5)\n    sys.exit(0)\nsys.exit(subprocess.run(['cmd', '/c', c]).returncode)\n";
    let host = json!({"name": "otpwin", "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", conpty], "agent": ["cmd", "/c"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, host], "remote_python": [crate::testkit::py()], "sidebar": true, "follow_cwd": false}));
    h.app.new_tab("otpwin", None);
    let pane = h.app.active_pane_id().unwrap();
    // A first connection: the host's key, a mistyped password, the
    // password, a code (four lines; each answered after a look).
    for (asked, answer) in [("fingerprint", &b"yes\r"[..]), ("Password:", b"wrong\r"), ("please try again", b"secret\r"), ("Verification code:", b"123456\r")] {
        assert!(h.wait_for(30.0, |h| h.shows(asked)), "asked: {asked}");
        h.wait_for(0.5, |_| false);
        h.app.model.panes.get_mut(&pane).unwrap().send(answer);
    }
    assert!(
        h.wait_for(90.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.shell_pid.is_some() && p.seen.1)),
        "PowerShell, after the refusal: {:?}",
        h.app.profile("otpwin").remote_shell()
    );
    assert_eq!(h.app.profile("otpwin").remote_shell(), crate::host::RemoteShell::Windows, "found and kept");
}

/// The shell a remote host runs commands with is found by trying, and
/// kept: weft's POSIX command first; it fails there (code 1, not ssh's own
/// 255), so Windows' (PowerShell); neither works: a shell weft does not
/// support, a plain ssh. Here `cmd /c` stands for a Windows host (Windows'
/// OpenSSH runs a command so): the terminal is PowerShell with weft's
/// integration (a command runs, its folder followed), the agent runs on
/// Python found by the list (Files lists a folder), and with no Python on
/// the list it says so as on any host. After a restart it opens so at once.
#[test]
#[cfg(windows)]
fn a_windows_host_gets_powershell_and_the_agent() {
    let Some(_) = crate::host::which("python.exe").filter(|p| !p.display().to_string().contains("WindowsApps")) else { return };
    // Neither POSIX nor Windows: refuses any command, naming it, a prompt
    // without one. (A custom profile moves on only where its shell says
    // so: see a_custom_way_in_that_fails_is_left_as_it_is.)
    let odd = "import sys\nif len(sys.argv) > 1:\n    sys.stdout.write(\"unknown command: '\" + sys.argv[1].split()[0] + \"'\\r\\n\")\n    sys.stdout.flush()\n    sys.exit(1)\nsys.stdout.write('odd> ')\nsys.stdout.flush()\nimport time\ntime.sleep(60)\n";
    let unreachable = "import sys\nsys.stdout.write('ssh: connect to host 10.0.0.9 port 22: Connection refused\\r\\n')\nsys.stdout.flush()\nsys.exit(255)\n";
    let py = |name: &str, script: &str| json!({"name": name, "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", script], "agent": [crate::testkit::py(), "-c", "0"]});
    let win = json!({"name": "win", "kind": "custom", "pty": ["cmd", "/c"], "agent": ["cmd", "/c"]});
    // Kept as Windows, POSIX now (Git Bash, no PowerShell on its PATH).
    let bash = "C:/Program Files/Git/bin/bash.exe";
    let sh = json!([bash, "-c", "export PATH=/usr/bin:/bin; eval \"$1\"", "x"]);
    let was_win = json!({"name": "waswin", "kind": "custom", "pty": sh, "agent": sh, "shell": "windows"});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, win, py("odd", odd), py("down", unreachable), was_win], "remote_python": [crate::testkit::py()], "sidebar": true, "follow_cwd": false}));
    let shows = |h: &Harness, id: usize, what: &str| h.app.model.panes.get(&id).is_some_and(|p| {
        let t = &p.term;
        t.lines_text(t.first_line(), t.end_line() + 1).contains(what)
    });
    let status = |h: &Harness, host: &str| h.app.model.conns.get(host).map(|c| c.status.clone());
    h.app.new_tab("win", None);
    let pane = h.app.active_pane_id().unwrap();
    // PowerShell, with weft's integration: it said it started, its prompt
    // was marked.
    assert!(h.wait_for(90.0, |h| h.app.model.panes[&pane].shell_pid.is_some() && h.app.model.panes[&pane].seen.1), "PowerShell with weft's integration");
    assert_eq!(h.app.profile("win").remote_shell(), crate::host::RemoteShell::Windows, "found and kept");
    assert!(std::fs::read_to_string(h.app.model.data.path("settings.json")).unwrap().contains("\"shell\": \"windows\""));
    h.app.model.panes.get_mut(&pane).unwrap().send(b"Write-Output ('hi-' + (40 + 2))\r");
    assert!(h.wait_for(30.0, |h| shows(h, pane, "hi-42")), "a command runs");
    assert!(h.wait_for(10.0, |h| h.app.model.panes[&pane].term.cwd.as_deref().is_some_and(|c| c.contains(':'))), "its folder, followed: {:?}", h.app.model.panes[&pane].term.cwd);
    // The agent: Python by the list; Files lists a folder.
    assert!(h.wait_for(90.0, |h| matches!(status(h, "win"), Some(crate::host::ConnStatus::Ready))), "the agent: {:?}", status(&h, "win"));
    let dir = h.dir.join("listed");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("from-windows.txt"), "x").unwrap();
    h.app.set_root("win", &dir.display().to_string().replace('\\', "/"));
    assert!(h.wait_for(30.0, |h| h.shows("from-windows.txt")), "Files lists it");
    // A folder opened as a file: the agent says it is one (Windows' Python
    // raises PermissionError for it, no IsADirectoryError): shown in Files,
    // not an editor tab with an error.
    std::fs::create_dir_all(dir.join("inside")).unwrap();
    std::fs::write(dir.join("inside").join("deeper.txt"), "x").unwrap();
    h.app.open_file("win", &dir.join("inside").display().to_string().replace('\\', "/"), 1);
    assert!(h.wait_for(30.0, |h| h.shows("deeper.txt") && !h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.host == "win")), "the folder in Files: {:?}", h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).map(|f| (f.path.clone(), f.error.clone())).collect::<Vec<_>>());
    // No Python on the list: said as on any host, with Windows' check.
    h.app.set_remote_python(vec!["no-such-python".into()]);
    h.app.reconnect("win");
    assert!(h.wait_for(90.0, |h| matches!(status(h, "win"), Some(crate::host::ConnStatus::Failed(e)) if e.starts_with(crate::host::NO_PYTHON) && e.contains("where python") && e.contains("Tried: no-such-python"))), "{:?}", status(&h, "win"));
    h.frames(2);
    assert!(h.shows("python…"), "the list's button");
    h.app.set_remote_python(vec![crate::testkit::py().into()]);
    // After a restart: PowerShell at once (weft's POSIX command not tried).
    h.restart();
    let again = h.app.model.panes.iter().find(|(_, p)| p.host == "win").map(|(id, _)| *id).expect("the session's tab");
    assert!(h.wait_for(90.0, |h| h.app.model.panes[&again].seen.1), "PowerShell at once");
    assert!(!shows(&h, again, "is not recognized"), "weft's POSIX command was not sent");
    // A shell weft does not know: after both tries, a plain ssh; said so.
    h.app.new_tab("odd", None);
    let odd_pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(90.0, |h| shows(h, odd_pane, "odd>") && !h.app.model.panes[&odd_pane].exited), "a plain session at last");
    assert_eq!(h.app.profile("odd").remote_shell(), crate::host::RemoteShell::Other);
    assert!(h.wait_for(30.0, |h| matches!(status(h, "odd"), Some(crate::host::ConnStatus::Failed(e)) if e == crate::host::UNSUPPORTED_SHELL)), "{:?}", status(&h, "odd"));
    // Kept as Windows, but POSIX now: PowerShell fails, POSIX is tried
    // (not given up on), found and kept.
    if std::path::Path::new(bash).is_file() {
        h.app.new_tab("waswin", None);
        let ww = h.app.active_pane_id().unwrap();
        assert!(h.wait_for(90.0, |h| h.app.model.panes[&ww].started_as == crate::host::RemoteShell::Posix && h.app.model.panes[&ww].seen.1 && !h.app.model.panes[&ww].exited), "POSIX, its prompt");
        assert_eq!(h.app.profile("waswin").remote_shell(), crate::host::RemoteShell::Posix, "found and kept");
        h.app.close_pane(ww);
    }
    // Two terminals of a host failing together: the second (started for
    // the shell already given up on) starts again for the one tried now,
    // not taken as that one failing.
    h.app.model.settings.profiles.iter_mut().filter(|p| p.name == "win").for_each(|p| p.set_remote_shell(crate::host::RemoteShell::Posix));
    h.app.model.shells.tried.remove("win");
    h.app.model.conns.remove("win");
    let w1 = h.app.spawn_pane("win", None);
    let w2 = h.app.spawn_pane("win", None);
    assert!(h.wait_for(90.0, |h| [w1, w2].iter().all(|id| h.app.model.panes[id].seen.1)), "both PowerShell");
    assert_eq!(h.app.profile("win").remote_shell(), crate::host::RemoteShell::Windows);
    h.app.close_pane(w1);
    h.app.close_pane(w2);
    // ssh's own failure: left as it is.
    h.app.new_tab("down", None);
    let down = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(60.0, |h| h.app.model.panes[&down].exited), "it ended");
    h.frames(5);
    assert_eq!(h.app.profile("down").remote_shell(), crate::host::RemoteShell::Posix, "255 is ssh's own failure");
    // (Its last words may be read after its end is seen.)
    assert!(h.wait_for(10.0, |h| shows(h, down, "Connection refused")), "its message stays");
    // The next run: one kept as unsupported is tried again as it opens
    // (it may have a shell weft supports now); still none: plain again.
    h.restart();
    let odd_again = h.app.model.panes.iter().find(|(_, p)| p.host == "odd").map(|(id, _)| *id).expect("the session's tab");
    assert!(h.wait_for(90.0, |h| h.app.profile("odd").remote_shell() == crate::host::RemoteShell::Other && h.app.model.panes.get(&odd_again).is_some_and(|p| p.started_as == crate::host::RemoteShell::Other)), "tried again, plain at last");
    assert!(h.wait_for(30.0, |h| shows(h, odd_again, "odd>")), "a plain session");
    let log = std::fs::read_dir(h.app.model.data.path("logs")).unwrap().filter_map(|e| std::fs::read_to_string(e.ok()?.path()).ok()).collect::<String>();
    assert!(log.contains("[odd]: kept as a shell weft does not support; trying a POSIX sh and Windows' PowerShell again"), "said in the log");
}

/// "Shells…" saves what was changed in it: a local shell set elsewhere while
/// it was open (the palette's Local shell) stays as set; a remote choice
/// saved there leaves this computer's alone. A new local choice is tried
/// again for every local profile, not only the one named "local".
#[test]
fn the_shells_window_saves_only_what_was_changed_in_it() {
    use crate::host::LocalShell;
    let ssh = json!({"name": "srv", "kind": "ssh", "target": "srv.example"});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, {"name": "mine", "kind": "local"}, ssh]}));
    h.app.open_shells_window();
    let mut w = h.app.model.shells.window.clone().unwrap();
    let elsewhere = if h.app.model.settings.local_shell == LocalShell::Cmd { LocalShell::Auto } else { LocalShell::Cmd };
    h.app.model.settings.local_shell = elsewhere;
    h.app.model.settings.unix_shell = "/bin/zsh".into();
    w.host = Some("srv".into());
    w.remote = "fish".into();
    h.app.save_shells(&mut w);
    assert_eq!(h.app.model.settings.local_shell, elsewhere, "the local shell set elsewhere stays");
    assert_eq!(h.app.model.settings.unix_shell, "/bin/zsh");
    assert_eq!(h.app.model.settings.remote_shells.get("srv").map(String::as_str), Some("fish"));
    // A new local choice: tried again for each local profile.
    h.app.model.shells.choice_off.insert("mine".into());
    h.app.open_shells_window();
    let mut w = h.app.model.shells.window.clone().unwrap();
    w.host = None;
    w.unix = "/bin/ksh".into();
    h.app.save_shells(&mut w);
    assert_eq!(h.app.model.settings.unix_shell, "/bin/ksh");
    assert!(!h.app.model.shells.choice_off.contains("mine"), "tried again for \"mine\" too");
    // Saved, then changed back in the same window and saved again: saved
    // (it was weighed against the values when the window opened).
    w.unix = "/bin/zsh".into();
    h.app.save_shells(&mut w);
    assert_eq!(h.app.model.settings.unix_shell, "/bin/zsh", "the change back is saved");
    // Set elsewhere (the palette) while the window is open, then a Save of
    // a remote choice: kept, shown, and kept by a second Save too.
    h.app.model.settings.unix_shell = "/bin/dash".into();
    w.remote = "/bin/ksh".into();
    h.app.save_shells(&mut w);
    assert_eq!((h.app.model.settings.unix_shell.as_str(), w.unix.as_str()), ("/bin/dash", "/bin/dash"), "kept and shown");
    h.app.save_shells(&mut w);
    assert_eq!(h.app.model.settings.unix_shell, "/bin/dash", "a second Save keeps it");
    // A window opened on a remote host, its local choice changed: tried
    // again for every local profile too.
    h.app.model.shells.choice_off.insert("mine".into());
    h.app.open_shells_window();
    let mut w = h.app.model.shells.window.clone().unwrap();
    w.host = Some("srv".into());
    w.unix = "/bin/mksh".into();
    h.app.save_shells(&mut w);
    assert_eq!(h.app.model.settings.unix_shell, "/bin/mksh");
    assert!(!h.app.model.shells.choice_off.contains("mine"), "a local change from a remote host's window");
}

/// A chosen shell named bash that does not start (a wrong binary, say):
/// the login shell instead. weft's command starts bash before it says which
/// shell it starts, so asking for that word left a chosen bash with no
/// fallback.
#[test]
fn a_chosen_bash_that_does_not_start_falls_back() {
    let bash = if cfg!(windows) { "C:/Program Files/Git/bin/bash.exe" } else { "/bin/bash" };
    if !std::path::Path::new(bash).is_file() {
        return;
    }
    let lo = json!({"name": "lo", "kind": "custom", "pty": [bash, "-c"], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, lo]}));
    let dir = h.dir.join("broken");
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bash");
    std::fs::write(&bad, "#!/bin/sh\nexit 3\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    h.app.save_shells(&mut crate::app::ShellsWindow { host: Some("lo".into()), remote: bad.display().to_string().replace('\\', "/"), ..Default::default() });
    h.app.new_tab("lo", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(90.0, |h| h.app.model.shells.choice_off.contains("lo")), "the chosen bash did not start, and that is told");
    assert!(
        h.wait_for(90.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.term.integrated && p.started_shell.is_none() && !p.exited)),
        "its login shell instead"
    );
}

/// bash's wls and wtable with no Python in the shell: wls prints ls' text
/// and weft fills its widget from the host's agent (the folder's entries,
/// a folder first); wtable's text is split into columns by weft.
#[test]
fn wls_and_wtable_need_no_python_in_the_shell() {
    let bash = if cfg!(windows) { crate::host::git_bash().map(|p| p.display().to_string()) } else { Some("/bin/bash".to_string()) };
    let Some(bash) = bash.filter(|b| std::path::Path::new(b).is_file()) else { return };
    let lo = json!({"name": "lo", "kind": "custom", "pty": [bash, "-c"], "agent": [bash, "-c"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, lo], "remote_python": [crate::testkit::py()], "sidebar": false, "follow_cwd": false}));
    // Not under the system's temp folder: Git Bash shows that as its own
    // /tmp, a path only msys knows (as in its OSC 7).
    let dir = std::env::current_dir().unwrap().join("target").join(format!("wls-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inner")).unwrap();
    std::fs::write(dir.join("zeta.txt"), "hello").unwrap();
    std::fs::write(dir.join(".hidden"), "x").unwrap();
    h.app.new_tab("lo", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(60.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.term.at_prompt() && p.term.integrated)), "bash with weft's integration");
    let cd = format!("cd '{}' && wls . && printf 'NAME  SIZE NOTE\\nalpha 1 first one\\nbeta  22 second\\n' | wtable\r", dir.display().to_string().replace(std::path::MAIN_SEPARATOR, "/"));
    h.app.model.panes.get_mut(&pane).unwrap().send(cd.as_bytes());
    let files = |h: &Harness| h.app.model.panes[&pane].widgets.iter().find_map(|w| match &w.kind {
        crate::app::WidgetKind::Files { entries, .. } if !entries.is_empty() => Some(entries.iter().map(|e| (e.name.clone(), e.size)).collect::<Vec<_>>()),
        _ => None,
    });
    assert!(h.wait_for(60.0, |h| files(h).is_some()), "the folder listed by the agent: {:?}", h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1));
    assert_eq!(files(&h).unwrap(), [("inner/".to_string(), 0), ("zeta.txt".to_string(), 5)], "a folder first, no dotfile");
    let table = |h: &Harness| h.app.model.panes[&pane].widgets.iter().find_map(|w| match &w.kind {
        crate::app::WidgetKind::Table { columns, data } => Some((columns.clone(), data.clone(), w.rows)),
        _ => None,
    });
    assert!(h.wait_for(30.0, |h| table(h).is_some()), "the table");
    let (cols, data, rows) = table(&h).unwrap();
    assert_eq!(cols, ["NAME", "SIZE", "NOTE"]);
    assert_eq!(data, [vec!["alpha", "1", "first one"], vec!["beta", "22", "second"]]);
    assert_eq!(rows, 3, "its rows are the lines printed");
    // The Files widget covers ls' lines: its header and one a name.
    let w = h.app.model.panes[&pane].widgets.iter().find(|w| matches!(w.kind, crate::app::WidgetKind::Files { .. })).unwrap();
    assert_eq!(w.rows, 3, "ls -l: total and two names");
    let _ = std::fs::remove_dir_all(&dir);
}

/// weft's own run empties the line with the key its integration bound in
/// every editing mode: bash in vi mode, in its command mode, with something
/// typed. (Ctrl-U there is no "empty the line": what was typed and the
/// command, taken as vi commands, went wrong.)
#[test]
fn a_run_empties_the_line_in_any_editing_mode() {
    let bash = if cfg!(windows) { crate::host::git_bash().map(|p| p.display().to_string()) } else { Some("/bin/bash".to_string()) };
    let Some(bash) = bash.filter(|b| std::path::Path::new(b).is_file()) else { return };
    let lo = json!({"name": "lo", "kind": "custom", "pty": [bash, "-c"], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, lo], "sidebar": false, "follow_cwd": false}));
    h.app.new_tab("lo", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(60.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.term.at_prompt() && p.clear_key)), "bash, its key bound");
    let shows = |h: &Harness, what: &str| h.app.model.panes.get(&pane).is_some_and(|p| p.term.lines_text(p.term.first_line(), p.term.end_line() + 1).contains(what));
    h.app.model.panes.get_mut(&pane).unwrap().send(b"set -o vi; echo vi-$((1+1))\r");
    assert!(h.wait_for(30.0, |h| shows(h, "vi-2") && h.app.model.panes[&pane].term.at_prompt()), "vi mode");
    h.app.model.panes.get_mut(&pane).unwrap().send(b"junk words");
    h.frames(3);
    std::thread::sleep(std::time::Duration::from_millis(300));
    // Into vi's command mode.
    h.app.model.panes.get_mut(&pane).unwrap().send(b"\x1b");
    std::thread::sleep(std::time::Duration::from_millis(600));
    h.frames(3);
    h.app.run_in_pane(pane, "echo weft-$((6*7))");
    assert!(h.wait_for(30.0, |h| shows(h, "weft-42") && h.app.model.panes[&pane].term.at_prompt()), "it ran: {:?}", h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1));
    assert!(!shows(&h, "junk words"), "what was typed is gone");
    assert!(!shows(&h, "command not found"), "nothing else ran");
}

/// The same in PowerShell with PSReadLine's Emacs mode (Esc is Meta there:
/// what was typed stayed, the command went after it).
#[test]
#[cfg(windows)]
fn a_run_empties_the_line_in_powershells_emacs_mode() {
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": false, "follow_cwd": false}));
    h.app.new_tab("local", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(90.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.term.at_prompt() && p.clear_key)), "PowerShell, its key bound");
    let text = |h: &Harness| h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1);
    // After the integration (it binds its keys again at each prompt: a
    // change of mode puts back that mode's own only).
    h.app.model.panes.get_mut(&pane).unwrap().send(b"Set-PSReadLineOption -EditMode Emacs; 'mode-' + 'set'\r");
    assert!(h.wait_for(60.0, |h| text(h).lines().any(|l| l.trim() == "mode-set") && h.app.model.panes[&pane].term.at_prompt()), "Emacs mode: {:?}", text(&h));
    h.app.model.panes.get_mut(&pane).unwrap().send(b"junk words");
    h.wait_for(1.0, |_| false);
    h.app.run_in_pane(pane, "'weft-' + 42");
    assert!(h.wait_for(60.0, |h| text(h).lines().any(|l| l.trim() == "weft-42")), "it ran alone: {:?}", text(&h));
    assert!(!text(&h).contains("junk words"), "what was typed is gone: {:?}", text(&h));
}

/// weft's own run (a block's Rerun, a command from the palette) on a host
/// whose shell has no start marks (dash): a block. It sends Ctrl-U, the
/// command and Enter at once, and that was taken for a line emptied, with
/// nothing typed: no block.
#[test]
fn a_run_on_a_dash_host_is_a_block() {
    let (bash, dash) = if cfg!(windows) { ("C:/Program Files/Git/bin/bash.exe", "C:/Program Files/Git/usr/bin/dash.exe") } else { ("/bin/bash", "/usr/bin/dash") };
    if !std::path::Path::new(bash).is_file() || !std::path::Path::new(dash).is_file() {
        return;
    }
    let lo = json!({"name": "lo", "kind": "custom", "pty": [bash, "-c"], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, lo]}));
    h.app.save_shells(&mut crate::app::ShellsWindow { host: Some("lo".into()), remote: dash.into(), ..Default::default() });
    h.app.new_tab("lo", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(60.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.seen.1 && p.term.at_prompt())), "dash, at its prompt");
    let done = |h: &Harness| h.app.model.panes[&pane].term.blocks.iter().filter(|b| b.state() == weft_core::term::BlockState::Done).count();
    let before = done(&h);
    h.app.run_in_pane(pane, "echo weft-ran");
    // Its block has the run's text (dash tells none of a command).
    assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.blocks.iter().any(|b| b.state() == weft_core::term::BlockState::Done && b.command == "echo weft-ran")), "the run's own text: {:?}", h.app.model.panes[&pane].term.blocks.iter().map(|b| b.command.clone()).collect::<Vec<_>>());
    assert!(h.wait_for(30.0, |h| done(h) > before), "a block: {:?}", h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1));
    // While a command runs (its start told by nothing but the Enter): not
    // at the prompt (a cd here or a run went into what ran), and a running
    // command for the close check.
    assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.at_prompt()), "at its prompt after echo");
    // A block of dash's has no command text: its rerun sends nothing (an
    // empty line went).
    let sent = h.app.model.panes[&pane].lines_sent;
    h.app.run_in_pane(pane, "");
    assert_eq!(h.app.model.panes[&pane].lines_sent, sent, "nothing sent for no command");
    h.app.run_in_pane(pane, "sleep 3");
    h.frames(3);
    assert!(!h.shows("pane is busy"), "sleep was sent");
    assert!(!h.app.model.panes[&pane].term.at_prompt(), "sleep runs");
    assert!(h.app.running_in(pane).is_some(), "the close check knows it runs");
    h.app.run_in_pane(pane, "echo too-early");
    h.frames(2);
    assert!(h.shows("pane is busy"), "refused while it runs");
    assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.at_prompt()), "its prompt again");
}

/// weft's own run on a host whose shell weft has nothing for (a plain ssh,
/// tcsh): it is sent. Its guessed blocks are out of sight by default, and
/// the terminal was never "at its prompt": "pane is busy" every time.
#[test]
fn a_run_on_a_plain_host_is_sent() {
    let shell = "import sys\nsys.stdout.write('$ ')\nsys.stdout.flush()\nfor line in sys.stdin:\n    sys.stdout.write('\\r\\nran: ' + line.strip().lstrip('\\x15') + '\\r\\n$ ')\n    sys.stdout.flush()\n";
    let plain = json!({"name": "plain", "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", shell], "agent": [crate::testkit::py(), "-c", "0"], "shell": "other"});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, plain], "sidebar": false, "follow_cwd": false}));
    h.app.new_tab("plain", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.at_prompt()), "at its prompt: {:?}", h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1));
    h.app.run_in_pane(pane, "echo weft-ran");
    assert!(h.wait_for(30.0, |h| h.shows("ran: echo weft-ran")), "sent");
    assert!(!h.shows("pane is busy"), "not refused");
}

/// A custom profile's own way in failing at once (docker's container not
/// running, kubectl's pod not found, any tool's words): left as it is,
/// not tried as Windows and then saved as "Other". Only a shell that
/// refuses weft's command in so many words moves it on.
#[test]
fn a_custom_way_in_that_fails_is_left_as_it_is() {
    let docker = "import sys\nsys.stdout.write('Error response from daemon: container 4f2a is not running\r\n')\nsys.stdout.flush()\nsys.exit(1)\n";
    let host = json!({"name": "box", "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", docker], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, host], "sidebar": false, "follow_cwd": false}));
    h.app.new_tab("box", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].exited), "it ended");
    std::thread::sleep(std::time::Duration::from_millis(900));
    h.frames(5);
    assert!(h.app.model.panes[&pane].exited, "not started again");
    assert_eq!(h.app.profile("box").remote_shell(), crate::host::RemoteShell::Posix, "the profile as it was");
}

/// ssh's own failures, in its words (English everywhere), are not taken
/// for a shell that refused weft's command: a bad option in ~/.ssh/config
/// too (it ends with 255, which by itself says nothing).
#[test]
fn ssh_says_it_failed_in_its_own_words() {
    for said in [
        "/home/u/.ssh/config: line 3: Bad configuration option: foo",
        "ssh: Could not resolve hostname x",
        "u@h: Permission denied (publickey).",
    ] {
        assert!(crate::app::ssh_failed(said), "{said}");
    }
    assert!(!crate::app::ssh_failed("'exec' is not recognized as an internal or external command"));
}

/// Files' "cd here" into a folder with a space, $, brackets and a quote:
/// the terminal's shell is in it after (`here` prints where it is).
fn cd_here_reaches(h: &mut Harness, pane: usize, here: &str) {
    let dir = h.dir.join("cd here $x (it's)");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.display().to_string().replace('\\', "/");
    assert!(h.wait_for(90.0, |h| h.app.model.panes[&pane].term.at_prompt()), "at its prompt");
    let cd = h.app.cd_in(pane, &path);
    h.app.run_in_pane(pane, &cd);
    // The cd's block done and the next prompt there (at the prompt alone
    // was still true before a busy PowerShell marked the cd's start).
    let cd_done = |h: &Harness| h.app.model.panes[&pane].term.blocks.iter().any(|b| b.state() == weft_core::term::BlockState::Done && b.command == cd);
    assert!(h.wait_for(90.0, |h| cd_done(h) && h.app.model.panes[&pane].term.at_prompt()), "after the cd");
    h.wait_for(0.5, |_| false);
    let sent = h.app.model.panes[&pane].lines_sent;
    h.app.run_in_pane(pane, here);
    let how = format!("sent {} (was {sent}), blocks {:?}, toasts {:?}", h.app.model.panes[&pane].lines_sent, h.app.model.panes[&pane].term.blocks.iter().rev().take(3).map(|b| (b.state(), b.command.clone())).collect::<Vec<_>>(), h.app.win.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>());
    // (90 s: Windows PowerShell, among the suite's other terminals, drew
    // half a command and stood for 30 s twice.)
    // A line that is the folder itself, as the shell prints where it is
    // (the cd's own line and a failure's message have the name too).
    // As the file system has it: Windows' short names (RUNNER~1, as CI's
    // temp folder is given) and links (macOS' /var) are the same folder.
    let real = std::fs::canonicalize(&dir).unwrap();
    let is_there = |l: &str| std::fs::canonicalize(l.trim()).is_ok_and(|p| p == real);
    assert!(
        h.wait_for(90.0, |h| h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1).lines().any(is_there)),
        "{cd}: {:?} ({how})",
        h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1)
    );
}

/// A terminal started again (Enter once it ended): its first commands are
/// in Records too. Its blocks are numbered from 1 again, and Records took
/// them for seen (the ones before the restart had those numbers).
#[test]
fn a_restarted_terminals_first_commands_are_recorded() {
    let shell = "import sys\nP = '\\x1b]133;A\\x07$ \\x1b]133;B\\x07'\nsys.stdout.write('\\x1b]7777;{\"t\":\"sh\"}\\x07' + P)\nsys.stdout.flush()\nfor line in sys.stdin:\n    c = line.strip()\n    if c == 'exit':\n        sys.exit(0)\n    sys.stdout.write('\\r\\n\\x1b]133;C\\x07out-' + c + '\\r\\n\\x1b]133;D;0\\x07' + P)\n    sys.stdout.flush()\n";
    let host = json!({"name": "marks", "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", shell], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, host], "sidebar": false, "follow_cwd": false}));
    assert!(h.app.model.settings.records.commands.on, "commands are recorded");
    h.app.new_tab("marks", None);
    let pane = h.app.active_pane_id().unwrap();
    let root = h.app.model.data.root.clone();
    let run = |h: &mut Harness, cmd: &str| {
        assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.at_prompt()), "at its prompt for {cmd}");
        h.app.model.panes.get_mut(&pane).unwrap().send(format!("{cmd}\r").as_bytes());
        let out = format!("out-{cmd}");
        assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.blocks.iter().any(|b| b.state() == weft_core::term::BlockState::Done && b.command == cmd)), "{cmd} ran: {out}");
        h.frames(3);
    };
    for cmd in ["first-a", "first-b"] {
        run(&mut h, cmd);
    }
    let before = crate::records::Item::Commands.size(&root);
    h.app.model.panes.get_mut(&pane).unwrap().send(b"exit\r");
    assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].exited), "it ended");
    h.app.win.actions.push(crate::app::Action::Restart(pane));
    assert!(h.wait_for(30.0, |h| !h.app.model.panes[&pane].exited && h.app.model.panes[&pane].term.at_prompt()), "started again");
    run(&mut h, "again-a");
    assert!(crate::records::Item::Commands.size(&root) > before, "the restarted terminal's first command is recorded");
}

/// A command in a shell that marks no start (dash, ksh, cmd) that changes
/// the folder: Records has the folder it ran in, not the next prompt's
/// (told in the same write as its end).
#[test]
fn a_records_folder_is_where_the_command_ran() {
    // A shell that marks no start (the sh family, cmd) and one that does
    // (bash, zsh, fish: after its first command too). Each command goes to
    // the next folder: /home/a, /tmp, /var.
    for (name, start) in [("dashlike", ""), ("bashlike", "\\x1b]133;C\\x07")] {
        let shell = format!(
            "import sys\nds = ['/home/a', '/tmp', '/var']\ndef p(d):\n    sys.stdout.write('\\x1b]133;A\\x07\\x1b]7;file://h' + d + '\\x07$ ')\n    sys.stdout.flush()\nsys.stdout.write('\\x1b]7777;{{\"t\":\"sh\"}}\\x07')\np(ds.pop(0))\nfor line in sys.stdin:\n    sys.stdout.write('{start}\\r\\nout\\r\\n\\x1b]133;D;0\\x07')\n    p(ds.pop(0))\n"
        );
        let host = json!({"name": name, "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", shell], "agent": [crate::testkit::py(), "-c", "0"]});
        let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, host], "sidebar": false, "follow_cwd": false}));
        h.app.new_tab(name, None);
        let pane = h.app.active_pane_id().unwrap();
        let root = h.app.model.data.root.clone();
        for (n, (cmd, was)) in [("cd /tmp", "/home/a"), ("cd /var", "/tmp")].into_iter().enumerate() {
            assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].term.at_prompt() && h.app.model.panes[&pane].term.cwd.as_deref() == Some(was)), "{name}: at its prompt in {was}");
            h.app.model.panes.get_mut(&pane).unwrap().send(format!("{cmd}\r").as_bytes());
            // As in the app: the command's end and the next prompt come
            // before the next frame (a local shell is that quick).
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(h.wait_for(30.0, |_| crate::records::load(&root).len() > n), "{name}: {cmd} recorded");
            let rec = crate::records::load(&root).pop().unwrap();
            assert_eq!(rec.cwd, was, "{name}: {cmd} ran in {was}: {rec:?}");
        }
    }
}

/// A terminal whose boot says it started nu (chosen, or the login shell)
/// takes nu's cd and quotes, not a POSIX sh's (`cd -- '…'`: nu has no such
/// flag); bash stays a POSIX sh's.
#[test]
fn a_terminal_that_started_nu_gets_nus_cd() {
    let says = |name: &str| format!("import sys, time\nsys.stdout.write('\\x1b]7777;{{\"t\":\"sh\"}}\\x07\\x1b]7777;{{\"t\":\"shell\",\"name\":\"{name}\",\"pid\":1}}\\x07$ ')\nsys.stdout.flush()\ntime.sleep(60)\n");
    let host = |n: &str, name: &str| json!({"name": n, "kind": "custom", "pty": [crate::testkit::py(), "-u", "-c", says(name)], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, host("nuhost", "nu"), host("bashhost", "bash")], "sidebar": false, "follow_cwd": false}));
    for (name, cd) in [("nuhost", "cd \"/home/u/it's\""), ("bashhost", r"cd -- '/home/u/it'\''s'")] {
        h.app.new_tab(name, None);
        let pane = h.app.active_pane_id().unwrap();
        assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].shell_pid.is_some()), "{name}: its shell said");
        assert_eq!(h.app.cd_in(pane, "/home/u/it's"), cd, "{name}");
    }
    // Files of one host send nothing to another's terminal (bashhost's is
    // the active one now).
    assert!(h.app.pane_of("nuhost").is_none() && h.app.pane_of("bashhost").is_some(), "the active terminal is bashhost's only");
}

/// weft's own run in a local terminal on Linux and macOS: the command as
/// it is. Esc was sent before it to empty the line (Windows' PowerShell's
/// way), and bash read Esc and its first letter as one key: `ls` ran as
/// `s`.
#[test]
#[cfg(unix)]
fn a_run_in_a_local_unix_terminal_keeps_its_first_letter() {
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": false, "follow_cwd": false}));
    h.app.new_tab("local", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(60.0, |h| h.app.model.panes[&pane].term.integrated && h.app.model.panes[&pane].term.at_prompt()), "at its prompt");
    // Something left on the line: emptied first.
    h.app.model.panes.get_mut(&pane).unwrap().send(b"junk");
    h.wait_for(1.0, |_| false);
    h.app.run_in_pane(pane, "echo weft-ran-$((40+2))");
    assert!(h.wait_for(30.0, |h| h.shows("weft-ran-42")), "ran as it is: {:?}", h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1));    // And "cd here": cd, not PowerShell's Set-Location (typed into bash).
    cd_here_reaches(&mut h, pane, "pwd");
}

/// The same in Windows' own shells, which get Esc first (it empties the
/// line there): PowerShell and cmd run the command whole.
#[test]
#[cfg(windows)]
fn a_run_in_a_local_windows_terminal_keeps_its_first_letter() {
    for (shell, cmd, out) in [("powershell", "echo weft-ran-$(40+2)", "weft-ran-42"), ("pwsh", "echo weft-ran-$(40+2)", "weft-ran-42"), ("cmd", "echo weft-ran-cmd", "weft-ran-cmd"), ("nu", "echo weft-ran-nu", "weft-ran-nu")] {
        if matches!(shell, "pwsh" | "nu") && crate::host::which(&format!("{shell}.exe")).is_none() {
            continue;
        }
        let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "local_shell": shell, "sidebar": false, "follow_cwd": false}));
        h.app.new_tab("local", None);
        let pane = h.app.active_pane_id().unwrap();
        assert!(h.wait_for(60.0, |h| h.app.model.panes[&pane].term.at_prompt()), "{shell}: at its prompt");
        // Something left on the line: emptied first.
        h.app.model.panes.get_mut(&pane).unwrap().send(b"junk");
        h.wait_for(1.0, |_| false);
        h.app.run_in_pane(pane, cmd);
        assert!(
            h.wait_for(30.0, |h| h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1).lines().any(|l| l.trim() == out)),
            "{shell}: ran as it is: {:?}",
            h.app.model.panes[&pane].term.lines_text(h.app.model.panes[&pane].term.first_line(), h.app.model.panes[&pane].term.end_line() + 1)
        );
        // Its block has its text (cmd's had none: read off the screen at
        // the Enter, before cmd echoed it), so History and rerun have it.
        assert!(
            h.wait_for(30.0, |h| h.app.model.panes[&pane].term.blocks.iter().any(|b| b.state() == weft_core::term::BlockState::Done && b.command == cmd)),
            "{shell}: the block's command: {:?}",
            h.app.model.panes[&pane].term.blocks.iter().map(|b| b.command.clone()).collect::<Vec<_>>()
        );
        // And "cd here", in this shell's own words.
        let here = match shell {
            "cmd" => "cd",
            "nu" => "pwd",
            // (Not Get-Location: Windows PowerShell looked its name up for
            // half a minute once, on a busy PC.)
            _ => "$PWD.Path",
        };
        cd_here_reaches(&mut h, pane, here);
    }
}

/// A chosen shell that does not start, on a host that asks a password and
/// a one-time code first, slowly: the login shell instead (it was judged
/// by the time and lines since the terminal opened: two lines, or over 20
/// s, and it just ended). One that started and was typed into, then ended
/// with an error, is the user's: kept.
#[test]
fn a_chosen_shell_after_a_password_and_a_code_still_falls_back() {
    let bash = if cfg!(windows) { "C:/Program Files/Git/bin/bash.exe" } else { "/bin/bash" };
    if !std::path::Path::new(bash).is_file() {
        return;
    }
    let otp = "printf 'Password: '; read -r a; printf 'Permission denied, please try again.\r\nVerification code: '; read -r b; eval \"$1\"";
    let lo = json!({"name": "lo", "kind": "custom", "pty": [bash, "-c", otp, "x"], "agent": [crate::testkit::py(), "-c", "0"]});
    let used = json!({"name": "used", "kind": "custom", "pty": [bash, "-c"], "agent": [crate::testkit::py(), "-c", "0"]});
    let dropped = json!({"name": "dropped", "kind": "custom", "pty": [bash, "-c"], "agent": [crate::testkit::py(), "-c", "0"]});
    let crashed = json!({"name": "crashed", "kind": "custom", "pty": [bash, "-c"], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, lo, used, dropped, crashed]}));
    let chosen = |name: &str, body: &str| -> String {
        let dir = h.dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("bash");
        std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        f.display().to_string().replace('\\', "/")
    };
    let (broken, reads, lost) = (chosen("broken", "exit 3"), chosen("reads", "read -r x; exit 3"), chosen("lost", "echo 'Connection to h closed by remote host.'; exit 255"));
    let killed = chosen("killed", "exit 255");
    h.app.save_shells(&mut crate::app::ShellsWindow { host: Some("crashed".into()), remote: killed, ..Default::default() });
    h.app.save_shells(&mut crate::app::ShellsWindow { host: Some("dropped".into()), remote: lost, ..Default::default() });
    h.app.save_shells(&mut crate::app::ShellsWindow { host: Some("lo".into()), remote: broken, ..Default::default() });
    h.app.save_shells(&mut crate::app::ShellsWindow { host: Some("used".into()), remote: reads, ..Default::default() });
    h.app.new_tab("lo", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(30.0, |h| h.shows("Password:")), "asked");
    // Slow: the password typed half a minute after the terminal opened.
    h.app.model.panes.get_mut(&pane).unwrap().started_at -= std::time::Duration::from_secs(30);
    // As a person types: a pause at each question (long enough for it to
    // be guessed a prompt; that is not the shell's).
    h.wait_for(0.8, |_| false);
    assert!(h.app.model.panes[&pane].term.prompted() && !h.app.model.panes[&pane].seen.1, "the question guessed, not taken for the shell's prompt");
    h.app.model.panes.get_mut(&pane).unwrap().send(b"secret\r");
    assert!(h.wait_for(30.0, |h| h.shows("Verification code:")), "asked again");
    h.wait_for(0.8, |_| false);
    h.app.model.panes.get_mut(&pane).unwrap().send(b"123456\r");
    assert!(h.wait_for(90.0, |h| h.app.model.shells.choice_off.contains("lo")), "the chosen shell did not start, and that is told");
    // Started again as the login shell: asked again.
    for answer in [&b"secret\r"[..], b"123456\r"] {
        assert!(h.wait_for(30.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.started_shell.is_none() && p.term.lines_text(p.term.first_line(), p.term.end_line() + 1).trim_end().ends_with(':'))), "asked after the restart");
        h.app.model.panes.get_mut(&pane).unwrap().send(answer);
    }
    assert!(
        h.wait_for(90.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.term.integrated && p.started_shell.is_none() && !p.exited)),
        "its login shell instead"
    );
    // Started, typed into, ended with 3: no fallback.
    h.app.new_tab("used", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(60.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.boot_ran && p.started_shell.is_some())), "weft's command ran");
    h.app.model.panes.get_mut(&pane).unwrap().send(b"false\r");
    assert!(h.wait_for(30.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.exited)), "it ended");
    h.wait_for(2.0, |_| false);
    assert!(!h.app.model.shells.choice_off.contains("used"), "a shell typed into is the user's");
    assert!(h.app.model.panes.get(&pane).is_some_and(|p| p.started_shell.is_some()), "not started again as the login shell");
    // Ended with 255 right after weft's command ran: ssh's own end (the
    // connection lost), not the chosen shell's.
    h.app.new_tab("dropped", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(60.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.exited)), "it ended");
    h.wait_for(2.0, |_| false);
    assert!(!h.app.model.shells.choice_off.contains("dropped"), "a lost connection is not the shell's failure");
    // 255 and nothing of a lost connection: a shell killed by a signal as
    // it started (ssh ends with 255 then too): the login shell instead.
    h.app.new_tab("crashed", None);
    assert!(h.wait_for(60.0, |h| h.app.model.shells.choice_off.contains("crashed")), "a shell that died as it started is fallen back from");
}

/// A terminal started again (Enter once it has ended) whose host has been
/// given a shell that does not start: the login shell instead, as for a new
/// terminal. The first start's prompt was kept as seen, and the chosen
/// shell's end was never judged: no word, and the same again at each Enter.
#[test]
fn a_restarted_terminal_falls_back_from_a_chosen_shell_too() {
    let bash = if cfg!(windows) { "C:/Program Files/Git/bin/bash.exe" } else { "/bin/bash" };
    if !std::path::Path::new(bash).is_file() {
        return;
    }
    let lo = json!({"name": "lo", "kind": "custom", "pty": [bash, "-c"], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, lo]}));
    h.app.new_tab("lo", None);
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(90.0, |h| h.app.model.panes[&pane].term.integrated && h.app.model.panes[&pane].seen.1), "its login shell, at its prompt");
    let bad = h.dir.join("badsh");
    std::fs::write(&bad, "#!/bin/sh\nexit 3\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    h.app.save_shells(&mut crate::app::ShellsWindow { host: Some("lo".into()), remote: bad.display().to_string().replace('\\', "/"), ..Default::default() });
    h.app.model.panes.get_mut(&pane).unwrap().send(b"exit\r");
    assert!(h.wait_for(30.0, |h| h.app.model.panes[&pane].exited), "it ended");
    h.app.win.actions.push(crate::app::Action::Restart(pane));
    assert!(h.wait_for(90.0, |h| h.app.model.shells.choice_off.contains("lo")), "the chosen shell did not start, and that is told");
    assert!(
        h.wait_for(90.0, |h| h.app.model.panes.get(&pane).is_some_and(|p| p.term.integrated && p.started_shell.is_none() && !p.exited)),
        "its login shell instead"
    );
}

/// What weft has in a host's shell is said where it is not everything, and
/// the shell can be chosen ("Shells…"). Here Git's shells stand for a
/// remote host: dash (partial: prompts, exit codes and the folder, not
/// the command's text, which is not kept as history); a chosen shell that
/// is not there, and one that does not start (said, the login shell
/// instead); a shell weft has nothing for (said; nothing guessed is shown).
#[test]
fn shells_say_what_weft_has_for_them_and_can_be_chosen() {
    let bash = "C:/Program Files/Git/bin/bash.exe";
    if !std::path::Path::new(bash).is_file() {
        return;
    }
    let lo = json!({"name": "lo", "kind": "custom", "pty": [bash, "-c"], "agent": [crate::testkit::py(), "-c", "0"]});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, lo], "remote_shells": {"lo": "dash"}}));
    let log = |h: &Harness| std::fs::read_dir(h.app.model.data.path("logs")).unwrap().filter_map(|e| std::fs::read_to_string(e.ok()?.path()).ok()).collect::<String>();
    let shows = |h: &Harness, id: usize, what: &str| h.app.model.panes.get(&id).is_some_and(|p| {
        let t = &p.term;
        t.lines_text(t.first_line(), t.end_line() + 1).contains(what)
    });
    assert!(!h.app.model.settings.guess_blocks, "guessed blocks are not shown unless asked for");
    // dash, chosen for the host: part of the integration, said once.
    h.app.new_tab("lo", None);
    let pane = h.app.active_pane_id().unwrap();
    // (Shown as it is said: a toast goes after a while.)
    assert!(h.wait_for(90.0, |h| h.shows("dash has part of weft's shell integration")), "said, and shown");
    assert!(h.wait_for(90.0, |h| h.app.model.panes[&pane].term.integrated && h.app.model.panes[&pane].seen.1), "dash, its prompts marked");
    assert_eq!(h.app.model.panes[&pane].started_shell.as_deref(), Some("dash"));
    assert!(log(&h).contains("[lo] dash has part of weft's shell integration. Not there: the text of a command you type"), "said: {}", log(&h));
    let at_prompt = |h: &Harness, id: usize| h.app.model.panes[&id].term.blocks.last().is_some_and(|b| b.state() == crate::term::BlockState::Prompt);
    assert!(h.wait_for(30.0, |h| at_prompt(h, pane)));
    h.app.model.panes.get_mut(&pane).unwrap().send(b"echo hi-$((40 + 2))\r");
    assert!(h.wait_for(60.0, |h| h.app.model.panes[&pane].term.blocks.iter().any(|b| b.state() == crate::term::BlockState::Done && b.exit == Some(0)) && at_prompt(h, pane)), "a command, its exit code");
    h.app.model.panes.get_mut(&pane).unwrap().send(b"(exit 3)\r");
    assert!(h.wait_for(60.0, |h| h.app.model.panes[&pane].term.blocks.iter().any(|b| b.exit == Some(3))), "a failing one's");
    let t = &h.app.model.panes[&pane].term;
    assert!(t.blocks.iter().all(|b| b.command.is_empty() && !b.guessed), "no text of a command is made up");
    assert!(h.app.model.history.get("lo").is_none_or(|v| v.is_empty()), "and none kept as history: {:?}", h.app.model.history.get("lo"));
    assert!(t.cwd.is_some(), "the folder");
    // A second terminal: not said again.
    let said = log(&h).matches("dash has part of").count();
    h.app.new_tab("lo", None);
    let second = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(90.0, |h| h.app.model.panes[&second].term.integrated), "the second");
    assert_eq!(log(&h).matches("dash has part of").count(), said, "once a run");
    // "Shells…": the table, and this host's choice.
    h.command("shells");
    h.frames(2);
    assert!(h.shows("Shells") && h.shows("On lo") && h.shows("This computer") && h.shows("Integration") && h.shows("full"), "the window: the choices, and the table");
    assert_eq!(h.app.model.shells.window.as_ref().unwrap().remote, "dash", "what is chosen now");
    h.app.model.shells.window.as_mut().unwrap().remote = " no-such-shell ".into();
    h.frames(1);
    h.click(h.at("Save"));
    h.frames(2);
    assert_eq!(h.app.model.settings.remote_shells.get("lo").map(String::as_str), Some("no-such-shell"), "kept, trimmed");
    assert!(std::fs::read_to_string(h.app.model.data.path("settings.json")).unwrap().contains("no-such-shell"));
    h.app.model.shells.window = None;
    // Chosen, and not there: said, and the login shell (bash here).
    h.app.new_tab("lo", None);
    let third = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(90.0, |h| h.shows("no-such-shell, is not there")), "said, and shown");
    assert!(h.shows("give its full path"), "a name: said to give its full path (the PATH a command gets is not the login's)");
    assert!(h.wait_for(90.0, |h| h.app.model.panes[&third].term.integrated && h.app.model.panes[&third].seen.1), "the login shell instead");
    assert!(log(&h).contains("the chosen shell no-such-shell is not there"), "said: {}", log(&h));
    // Chosen, there, and it does not start: said, and the login shell.
    let unix = |p: &std::path::Path| p.display().to_string().replace('\\', "/");
    let bad = h.dir.join("badsh");
    std::fs::write(&bad, "#!/bin/sh\nexit 3\n").unwrap();
    h.app.save_shells(&mut crate::app::ShellsWindow { host: Some("lo".into()), remote: unix(&bad), ..Default::default() });
    h.app.new_tab("lo", None);
    assert!(h.wait_for(90.0, |h| h.app.model.shells.choice_off.contains("lo")), "it did not start: {}", log(&h));
    assert!(log(&h).contains("badsh ended with code 3 before its prompt; its login shell instead"), "said: {}", log(&h));
    let fourth = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(90.0, |h| h.app.model.panes.get(&fourth).is_some_and(|p| p.term.integrated && p.started_shell.is_none() && !p.exited)), "the login shell instead");
    // A shell weft has nothing for: said; a terminal as any other, and no
    // block guessed from its output is shown.
    let odd = h.dir.join("oddsh");
    std::fs::write(&odd, "#!/bin/sh\nPS1='odd> ' exec /bin/sh \"$@\"\n").unwrap();
    h.app.save_shells(&mut crate::app::ShellsWindow { host: Some("lo".into()), remote: unix(&odd), ..Default::default() });
    assert!(h.app.shell_choice("lo").is_some(), "a new choice is tried again");
    h.app.new_tab("lo", None);
    let fifth = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(90.0, |h| h.app.model.panes[&fifth].seen.1), "its prompt was told");
    assert!(log(&h).contains("oddsh has no shell integration in weft: a terminal as any other. Not there: command blocks"), "said: {}", log(&h));
    h.app.model.panes.get_mut(&fifth).unwrap().send(b"echo odd-$((40 + 2))\r");
    assert!(h.wait_for(30.0, |h| shows(h, fifth, "odd-42")), "it runs");
    h.frames(40);
    let p = &h.app.model.panes[&fifth];
    assert!(!p.term.integrated && p.term.blocks.is_empty(), "nothing guessed is shown: {:?}", p.term.blocks.len());
    assert!(h.app.model.history.get("lo").is_none_or(|v| v.is_empty()), "nor kept");
    // What is said of each kind.
    assert!(crate::app::shell_notice_text("bash").is_none() && crate::app::shell_notice_text("/usr/bin/zsh").is_none());
    assert!(crate::app::shell_notice_text("cmd").is_some_and(|t| t.contains("exit codes")));
    assert!(crate::app::shell_notice_text("tcsh").is_some_and(|t| t.contains("no shell integration") && t.contains("Shells…")));
}

/// A serial console's traffic is logged on this PC, both ways with times,
/// and read back in "Serial console log": text or raw, output, input or
/// both, with or without times, searched. "Serial console…" starts on the
/// session's own host.
#[test]
fn serial_consoles_are_logged_and_read_back() {
    use weft_core::serial_log::Dir;
    let mut h = Harness::new(json!({}));
    // The dialog starts on the host of the terminal that has the keyboard.
    h.app.model.settings.profiles.push(crate::host::Profile::ssh("u@board-host -p 22008"));
    h.app.open_serial_dialog_on(Some("u@board-host:22008"));
    assert_eq!(h.app.win.serial_dialog.as_ref().unwrap().host, "u@board-host:22008", "the session's host");
    h.app.win.serial_dialog = None;
    // A console (no port here: the traffic is put in by hand).
    h.app.open_serial("local", "COM99", 115_200);
    h.frames(3);
    let id = h.app.active_pane_id().unwrap();
    h.app.open_serial_dialog();
    assert_eq!(h.app.win.serial_dialog.as_ref().unwrap().host, "local", "a serial tab's: the host its port is on");
    h.app.win.serial_dialog = None;
    {
        let p = h.app.model.panes.get_mut(&id).unwrap();
        // (No port here: as if it had opened; an ended tab sends nothing.)
        p.exited = false;
        let log = p.serial_log.as_mut().expect("a serial tab keeps a log");
        log.write(Dir::Rx, b"U-Boot 2024.01\r\n\x1b[1mlogin\x1b[0m: ");
        p.send(b"root\r");
        p.serial_log.as_mut().unwrap().write(Dir::Rx, b"root\r\nPassword: \r\n# ");
    }
    let path = h.app.model.panes[&id].serial_log.as_ref().unwrap().path();
    assert!(path.starts_with(h.app.model.data.path("logs")), "in data/logs on this PC");
    // Read back: from the tab's menu entry.
    h.app.win.actions.push(crate::app::Action::SerialLog("COM99".into()));
    h.frames(3);
    assert!(h.app.win.serial_log.is_some(), "the viewer opened");
    assert!(h.shows("U-Boot 2024.01") && h.shows("login: root"), "the device's lines, as text");
    assert!(h.texts.iter().any(|(t, _)| t == "root"), "and what was sent");
    assert!(h.texts.iter().any(|(t, _)| t.len() == 23 && t.starts_with("20") && t.contains('.')), "with times");
    // Only what was sent.
    h.click(h.at("input"));
    h.frames(2);
    assert!(!h.shows("U-Boot") && h.texts.iter().any(|(t, _)| t == "root"), "input only");
    // Only what came.
    h.click(h.at("output"));
    h.frames(2);
    assert!(h.shows("U-Boot") && h.shows("login: root") && !h.texts.iter().any(|(t, _)| t == "root"), "output only");
    // Raw: the escapes written out.
    h.click(h.at("raw"));
    h.frames(2);
    assert!(h.shows("\\e[1mlogin\\e[0m: root\\r\\n"), "raw");
    h.click(h.at("text"));
    // No times.
    h.click(h.at("times"));
    h.frames(2);
    assert!(!h.texts.iter().any(|(t, _)| t.len() == 23 && t.starts_with("20") && t.contains('.')), "times hidden");
    // Searched (both ways again).
    h.click(h.at("in + out"));
    h.click(h.at("search lines"));
    h.type_text("boot");
    h.frames(3);
    assert!(h.shows("U-Boot") && !h.shows("login: root") && h.shows("1 of 5 lines"), "found, any case");
    // The choices are kept.
    let s = h.app.model.settings.search;
    assert!(!s.serial_raw && !s.serial_times && s.serial_show == weft_core::serial_log::Show::Both);
    // As text in the editor.
    h.click(h.at("Open in editor"));
    h.frames(3);
    assert!(h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.text == "U-Boot 2024.01\n"), "the lines shown, as text");
}

/// git where the files are: Files marks what changed (M, ?, a dot on a
/// folder with a change in it); the Git tab lists the changes, shows a
/// file's diff, stages, commits (the message cleared, the list empty
/// after), and discards a change only when asked twice.
#[test]
fn git_changes_are_shown_staged_and_committed() {
    let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
    let dir = std::env::temp_dir().join(format!("weft-git-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    if !git(&dir, &["init", "-q"]) {
        return; // no git here
    }
    for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
        git(&dir, &["config", k, v]);
    }
    std::fs::write(dir.join("src/kept.rs"), "fn a() {}\n").unwrap();
    std::fs::write(dir.join("README.md"), "one\n").unwrap();
    assert!(git(&dir, &["add", "-A"]) && git(&dir, &["commit", "-q", "-m", "first"]), "a first commit");
    std::fs::write(dir.join("src/kept.rs"), "fn a() {}\nfn b() {}\n").unwrap();
    std::fs::write(dir.join("new file.txt"), "hello\n").unwrap();
    std::fs::write(dir.join("README.md"), "one\ntwo\n").unwrap();
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    // Files: the letters, on the rows they are about.
    let row_mark = |h: &Harness, name: &str, mark: &str| {
        let Some(r) = h.texts.iter().find(|(t, _)| t == name).map(|(_, r)| *r) else { return false };
        h.texts.iter().any(|(t, m)| t == mark && (m.center().y - r.center().y).abs() < 6.0)
    };
    assert!(h.wait_for(20.0, |h| row_mark(h, "README.md", "M") && row_mark(h, "new file.txt", "?") && row_mark(h, "src", "•")), "marked: {:?}", h.texts.iter().map(|t| &t.0).take(60).collect::<Vec<_>>());
    assert!(h.shows("· 3 changes"), "the branch line says how much changed");
    // The same through an agent (a remote host's git): the agent's own.
    if let Some(bash) = crate::host::git_bash().map(|p| p.display().to_string()).or_else(|| (!cfg!(windows)).then(|| "/bin/bash".to_string())) {
        h.app.model.settings.profiles.push(serde_json::from_value(json!({"name": "lo", "kind": "custom", "pty": [bash.clone(), "-c"], "agent": [bash, "-c"]})).unwrap());
        let top = h.app.git_status_at("lo", &root);
        assert!(top.is_none(), "asked for, not known yet");
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut same = false;
        while !same && std::time::Instant::now() < end {
            same = h.app.git_status_at("lo", &root).is_some_and(|v| v.status.changed() == 3 && v.status.files.iter().any(|f| f.path == "new file.txt" && f.untracked));
            h.frames(1);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(same, "the agent's git says the same");
    }
    // The Git tab.
    h.app.win.side.tab = crate::app::SideTab::Git;
    assert!(h.wait_for(10.0, |h| h.shows("Changes (2)") && h.shows("Untracked (1)")), "the changes listed");
    // A file's diff, in its tab.
    h.click(h.at_exact("README.md"));
    assert!(h.wait_for(10.0, |h| h.has("two") && h.shows("Δ README.md")), "its diff");
    // Discard: once is not enough.
    h.frames(2);
    // Stage README and the new file, then commit.
    let plus = |h: &Harness, name: &str| {
        let r = h.texts.iter().find(|(t, _)| t == name).map(|(_, r)| *r).unwrap();
        h.texts.iter().filter(|(t, m)| t == "+" && (m.center().y - r.center().y).abs() < 6.0).map(|(_, m)| m.center()).next().unwrap()
    };
    let p = plus(&h, "README.md");
    h.click(p);
    assert!(h.wait_for(10.0, |h| h.shows("Staged (1)")), "staged");
    let p = plus(&h, "new file.txt");
    h.click(p);
    assert!(h.wait_for(10.0, |h| h.shows("Staged (2)")), "the new file staged");
    h.click(h.at("commit message"));
    h.type_text("second: readme and a new file");
    h.frames(2);
    h.click(h.at("Commit 2 files"));
    assert!(h.wait_for(15.0, |h| h.app.win.git.message.is_empty() && h.shows("Changes (1)") && !h.shows("Staged (")), "committed");
    let log = std::process::Command::new("git").arg("-C").arg(&dir).args(["log", "--oneline"]).output().unwrap();
    assert!(String::from_utf8_lossy(&log.stdout).contains("second: readme and a new file"), "in git's log");
    // Discard the last change: asked twice.
    let undo = |h: &Harness, label: &str| {
        let r = h.texts.iter().find(|(t, _)| t.ends_with("kept.rs")).map(|(_, r)| *r).unwrap();
        h.texts.iter().filter(|(t, m)| t == label && (m.center().y - r.center().y).abs() < 6.0).map(|(_, m)| m.center()).next()
    };
    let u = undo(&h, "↶").expect("discard");
    h.click(u);
    h.frames(2);
    assert!(h.shows("Changes (1)") && h.has("Discard?"), "asked first");
    let u = undo(&h, "Discard?").unwrap();
    h.click(u);
    assert!(h.wait_for(10.0, |h| h.shows("nothing changed")), "thrown away");
    assert_eq!(std::fs::read_to_string(dir.join("src/kept.rs")).unwrap().replace("\r\n", "\n"), "fn a() {}\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file's diff opens in its tab: what changed inside a changed line
/// marked (`f(a, b, c)` → `f(a, dd)`: "b, c" gone, "dd" new), side by side
/// the old and the new on one row, and a changed line as one line.
#[test]
fn a_diff_tab_shows_what_changed_in_a_line() {
    let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
    let dir = std::env::temp_dir().join(format!("weft-gitdiff-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    if !git(&dir, &["init", "-q"]) {
        return; // no git here
    }
    for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
        git(&dir, &["config", k, v]);
    }
    std::fs::write(dir.join("f.rs"), "fn f(a, b, c) {\n    body();\n}\n").unwrap();
    assert!(git(&dir, &["add", "f.rs"]) && git(&dir, &["commit", "-q", "-m", "first"]));
    std::fs::write(dir.join("f.rs"), "fn f(a, dd) {\n    body();\n}\n").unwrap();
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    h.app.win.side.tab = crate::app::SideTab::Git;
    assert!(h.wait_for(20.0, |h| h.shows("Changes (1)")), "listed");
    h.click(h.at_exact("f.rs"));
    assert!(h.wait_for(10.0, |h| h.has("fn f(a, dd) {")), "its tab: {:?}", h.texts.iter().map(|t| &t.0).take(60).collect::<Vec<_>>());
    let f = h.app.win.editor.tabs.iter().find(|f| f.diff.is_some()).expect("a diff tab");
    let d = f.diff.as_ref().unwrap();
    let lines = &d.files[0].hunks[0].lines;
    let part = |i: usize| lines[i].marks.iter().map(|&(a, b)| lines[i].text[a..b].to_string()).collect::<Vec<_>>();
    assert_eq!((part(0), part(1)), (vec!["b, c".to_string()], vec!["dd".to_string()]), "what changed in the line");
    assert!(h.shows("+1") && h.shows("−1"), "its counts");
    // Side by side: the old and the new on one row.
    h.click(h.at_exact("Side by side"));
    h.frames(2);
    let row = |h: &Harness, t: &str| h.texts.iter().find(|(s, _)| s == t).map(|(_, r)| r.center().y);
    let (old, new) = (row(&h, "fn f(a, b, c) {").expect("the old"), row(&h, "fn f(a, dd) {").expect("the new"));
    assert!((old - new).abs() < 2.0, "on one row");
    // Inline, a changed line as one: what went and what came in one line.
    h.click(h.at_exact("Inline"));
    h.frames(1);
    h.click(h.at("changed line as one"));
    h.frames(2);
    assert!(h.has("fn f(a, b, cdd) {"), "one line: {:?}", h.texts.iter().map(|t| &t.0).filter(|t| t.contains("fn f")).collect::<Vec<_>>());
    assert!(h.app.model.settings.diff.one_line, "kept in settings");
    // Next / Previous change (F7 / Shift+F7, Keyboard shortcuts' commands):
    // Shift+F7 goes back, not on; in a terminal F7 is the program's (mc).
    std::fs::write(dir.join("f.rs"), "fn f(a, dd) {
    body();
}







fn g() {}
").unwrap();
    h.click(h.at_exact("Reload"));
    let at = |h: &Harness| h.app.win.editor.tabs.iter().find_map(|f| f.diff.as_ref()).map(|d| d.at_change()).unwrap_or_default();
    assert!(h.wait_for(10.0, |h| at(h).1 == 2), "two changes: {:?}", at(&h));
    h.ctx.memory_mut(|m| m.focused().map(|f| m.surrender_focus(f)));
    h.key(Key::F7, Modifiers::NONE);
    assert_eq!(at(&h).0, 1, "F7: the next");
    h.key(Key::F7, Modifiers::SHIFT);
    assert_eq!(at(&h).0, 0, "Shift+F7: the previous");
    let pane = h.app.active_pane_id().unwrap();
    h.ctx.memory_mut(|m| m.request_focus(egui::Id::new(("pane", pane))));
    h.frames(1);
    h.app.model.panes.get_mut(&pane).unwrap().sent_log.clear();
    h.key(Key::F7, Modifiers::NONE);
    assert!(at(&h).0 == 0 && h.app.model.panes[&pane].sent_log.windows(5).any(|w| w == b"\x1b[18~"), "the program's F7");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Conflicts: a file taken as theirs in the Git tab is resolved so, one
/// the other side deleted is deleted; in the editor a conflict block is
/// put back as both sides (the file unsaved until saved).
#[test]
fn conflicts_are_resolved_by_side_and_by_block() {
    let run = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| (o.status.success(), String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"))).unwrap_or((false, String::new()));
    let dir = std::env::temp_dir().join(format!("weft-conflict-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    if !run(&dir, &["init", "-q"]).0 {
        return; // no git here
    }
    for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false"), ("core.autocrlf", "false"), ("merge.conflictStyle", "merge")] {
        run(&dir, &["config", k, v]);
    }
    let w = |name: &str, t: &str| std::fs::write(dir.join(name), t).unwrap();
    w("a.txt", "top\nmid\nend\n");
    w("b.txt", "one\ntwo\n");
    w("gone.txt", "x\n");
    assert!(run(&dir, &["add", "."]).0 && run(&dir, &["commit", "-qm", "base"]).0);
    let main = run(&dir, &["symbolic-ref", "--short", "HEAD"]).1.trim().to_string();
    assert!(run(&dir, &["checkout", "-qb", "feature"]).0);
    w("a.txt", "top\nTHEIRS\nend\n");
    w("b.txt", "one\nthem\n");
    assert!(run(&dir, &["rm", "-q", "gone.txt"]).0 && run(&dir, &["commit", "-qam", "theirs"]).0);
    assert!(run(&dir, &["checkout", "-q", &main]).0);
    w("a.txt", "top\nOURS\nend\n");
    w("b.txt", "one\nus\n");
    w("gone.txt", "y\n");
    assert!(run(&dir, &["commit", "-qam", "ours"]).0);
    assert!(!run(&dir, &["merge", "-q", "feature"]).0, "in conflict");
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    h.app.win.side.tab = crate::app::SideTab::Git;
    assert!(h.wait_for(20.0, |h| h.shows("Conflicts (3)")), "listed: {:?}", h.texts.iter().map(|t| &t.0).take(60).collect::<Vec<_>>());
    // A row's own button (theirs, ours) by its file's name.
    let button = |h: &Harness, name: &str, b: &str| {
        let r = h.texts.iter().find(|(t, _)| t == name).map(|(_, r)| *r).unwrap();
        h.texts.iter().filter(|(t, m)| t == b && (m.center().y - r.center().y).abs() < 6.0).map(|(_, m)| m.center()).next().unwrap()
    };
    let p = button(&h, "a.txt", "theirs");
    h.click(p);
    assert!(h.wait_for(15.0, |h| h.shows("Conflicts (2)")), "a.txt resolved");
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap().replace("\r\n", "\n"), "top\nTHEIRS\nend\n");
    assert_eq!(run(&dir, &["show", ":a.txt"]).1, "top\nTHEIRS\nend\n", "staged so");
    // Theirs deleted it: deleted.
    let p = button(&h, "gone.txt", "theirs");
    h.click(p);
    assert!(h.wait_for(15.0, |h| h.shows("Conflicts (1)")), "gone.txt resolved");
    assert!(!dir.join("gone.txt").exists() && run(&dir, &["ls-files", "gone.txt"]).1.is_empty(), "deleted");
    // b.txt in the editor: its block put back as both.
    h.app.open_file("local", &format!("{root}/b.txt"), 1);
    assert!(h.wait_for(10.0, |h| h.has("\u{26a0} 1 conflict") && h.has("Use both")), "the bar: {:?}", h.texts.iter().map(|t| &t.0).take(80).collect::<Vec<_>>());
    assert!(h.has("Use ours (HEAD)") && h.has("Use theirs (feature)"), "the sides' names");
    h.click(h.at_exact("Use both"));
    h.frames(2);
    let f = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).find(|f| f.path.ends_with("b.txt")).unwrap();
    assert_eq!(f.text.replace("\r\n", "\n"), "one\nus\nthem\n");
    assert!(f.dirty, "to be saved");
    assert!(!h.has("Use both"), "no bar once none is left");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Blame: a file's lines each with its commit (its author, a line changed
/// here not committed yet); a click shows that commit's change in a tab of
/// its own (the blame kept), a double-click opens the file at the line.
#[test]
fn a_blame_tab_shows_each_lines_commit() {
    let run = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
    let dir = std::env::temp_dir().join(format!("weft-blame-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    if !run(&dir, &["init", "-q"]) {
        return; // no git here
    }
    run(&dir, &["config", "commit.gpgsign", "false"]);
    let f = dir.join("sub").join("f.txt");
    std::fs::write(&f, "alpha\nbeta\n").unwrap();
    assert!(run(&dir, &["add", "."]) && run(&dir, &["-c", "user.name=Ann Author", "-c", "user.email=a@example.com", "commit", "-q", "-m", "the first"]));
    std::fs::write(&f, "alpha\nbeta\ngamma\n").unwrap();
    assert!(run(&dir, &["-c", "user.name=Bo Builder", "-c", "user.email=b@example.com", "commit", "-qam", "gamma added"]));
    std::fs::write(&f, "ALPHA\nbeta\ngamma\n").unwrap();
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.open_blame("local", &format!("{root}/sub/f.txt"));
    let texts = |h: &Harness| h.texts.iter().map(|t| t.0.clone()).take(80).collect::<Vec<_>>();
    assert!(h.wait_for(20.0, |h| h.has("uncommitted") && h.has("Ann Author") && h.has("Bo Builder") && h.has("gamma")), "the blame: {:?}", texts(&h));
    assert!(h.shows("Blame f.txt"), "its tab");
    assert!(h.has("3 lines \u{b7} 2 commits"), "{:?}", texts(&h));
    // A click on Bo's line, its commit's side: that commit's change, in a
    // diff tab of its own (on the text: nothing, a double-click's first).
    h.click(h.at_exact("gamma"));
    h.frames(3);
    assert!(!h.app.win.editor.tabs.iter().any(|f| f.diff.as_ref().is_some_and(|d| matches!(d.spec, crate::diffview::DiffSpec::Commit { .. }))), "not from the text");
    h.click(h.at_exact("Bo Builder"));
    let commit_tab = |h: &Harness| h.app.win.editor.tabs.iter().any(|f| f.diff.as_ref().is_some_and(|d| matches!(&d.spec, crate::diffview::DiffSpec::Commit { paths, .. } if paths == &vec!["sub/f.txt".to_string()]) && !d.files.is_empty()));
    assert!(h.wait_for(15.0, commit_tab), "the commit's diff");
    assert!(h.app.win.editor.tabs.iter().any(|f| f.diff.as_ref().is_some_and(|d| d.spec.is_blame())), "the blame kept");
    // Back to the blame: a double-click opens the file at that line.
    let bi = h.app.win.editor.tabs.iter().position(|f| f.diff.as_ref().is_some_and(|d| d.spec.is_blame())).unwrap();
    h.app.win.editor.active = bi;
    assert!(h.wait_for(5.0, |h| h.has("gamma")));
    let at = h.at_exact("gamma");
    h.double_click(at);
    assert!(h.wait_for(10.0, |h| h.app.win.editor.tabs.iter().any(|t| t.diff.is_none() && h.app.model.docs[t.doc].path.ends_with("sub/f.txt"))), "the file opened");
    // Outside a work tree: said so.
    let out = std::env::temp_dir().join(format!("weft-blame-none-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("x.txt"), "x\n").unwrap();
    let n = h.app.win.editor.tabs.len();
    h.app.open_blame("local", &format!("{}/x.txt", out.display().to_string().replace('\\', "/")));
    assert!(h.wait_for(15.0, |h| h.app.win.git.blame_wanted.is_none()), "answered");
    h.frames(2);
    assert_eq!(h.app.win.editor.tabs.len(), n, "no tab for it");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&out);
}

/// Amend: ticked, the last commit's message is filled in (and a warning
/// when that commit is on its upstream already); the commit made again,
/// one commit still. Unticked, the message typed before comes back.
#[test]
fn amend_changes_the_last_commit() {
    let run = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| (o.status.success(), String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"))).unwrap_or((false, String::new()));
    let dir = std::env::temp_dir().join(format!("weft-amend-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    if !run(&dir, &["init", "-q"]).0 {
        return; // no git here
    }
    for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
        run(&dir, &["config", k, v]);
    }
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    assert!(run(&dir, &["add", "a.txt"]).0 && run(&dir, &["commit", "-q", "-m", "first", "-m", "its body"]).0);
    // On its upstream already (a remote branch where HEAD is).
    let branch = run(&dir, &["symbolic-ref", "--short", "HEAD"]).1.trim().to_string();
    assert!(run(&dir, &["update-ref", &format!("refs/remotes/origin/{branch}"), "HEAD"]).0);
    run(&dir, &["config", "remote.origin.url", "https://example.com/r.git"]);
    run(&dir, &["config", "remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"]);
    run(&dir, &["config", &format!("branch.{branch}.remote"), "origin"]);
    run(&dir, &["config", &format!("branch.{branch}.merge"), &format!("refs/heads/{branch}")]);
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    h.app.win.side.tab = crate::app::SideTab::Git;
    assert!(h.wait_for(20.0, |h| h.shows("nothing changed") && h.has("Amend")), "the Git tab");
    // Unticked, what was typed comes back.
    h.app.win.git.message = "a draft".into();
    h.click(h.at_exact("Amend"));
    assert!(h.wait_for(10.0, |h| h.app.win.git.message == "first\n\nits body"), "the last message: {:?}", h.app.win.git.message);
    assert!(h.has("Amend last commit"), "its button");
    assert!(h.texts.iter().any(|(t, _)| t.contains(&format!("on origin/{branch} already"))), "pushed already: warned");
    h.click(h.at_exact("Amend"));
    h.frames(2);
    assert_eq!(h.app.win.git.message, "a draft", "put back");
    assert!(h.has("Commit 0 files"), "a commit again");
    // Ticked, a file staged and the message changed: the last commit made again.
    h.click(h.at_exact("Amend"));
    assert!(h.wait_for(10.0, |h| h.app.win.git.message == "first\n\nits body"), "filled in again");
    std::fs::write(dir.join("b.txt"), "two\n").unwrap();
    assert!(run(&dir, &["add", "b.txt"]).0);
    assert!(h.wait_for(15.0, |h| h.has("Amend with 1 file")), "with what is staged");
    h.app.win.git.message = "first, amended".into();
    h.frames(1);
    h.click(h.at_exact("Amend with 1 file"));
    // (The draft typed before Amend: back.)
    assert!(h.wait_for(15.0, |h| h.app.win.git.message == "a draft" && h.shows("nothing changed")), "amended: {:?}", h.app.win.git.message);
    assert_eq!(run(&dir, &["log", "--format=%s"]).1, "first, amended\n", "one commit, its message changed");
    assert!(run(&dir, &["show", "--name-only", "--format="]).1.contains("b.txt"), "the file in it");
    assert!(h.wait_for(5.0, |h| h.has("Commit 0 files")), "Amend off after it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A work tree's diff tab stages the lines picked alone, then a hunk;
/// the staged diff unstages; a hunk discarded at a second press.
#[test]
fn a_diff_tab_stages_unstages_and_discards_lines() {
    let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
    let out = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n")).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("weft-partial-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    if !git(&dir, &["init", "-q"]) {
        return; // no git here
    }
    for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")] {
        git(&dir, &["config", k, v]);
    }
    std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
    assert!(git(&dir, &["add", "a.txt"]) && git(&dir, &["commit", "-q", "-m", "first"]));
    std::fs::write(dir.join("a.txt"), "one\nTWO\nthree\nFOUR\nfive\n").unwrap();
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    h.app.win.side.tab = crate::app::SideTab::Git;
    assert!(h.wait_for(20.0, |h| h.shows("Changes (1)")), "listed");
    h.click(h.at_exact("a.txt"));
    let texts = |h: &Harness| h.texts.iter().map(|t| t.0.clone()).take(80).collect::<Vec<_>>();
    assert!(h.wait_for(10.0, |h| h.has("TWO") && h.has("Stage hunk") && h.has("Discard hunk\u{2026}")), "its tab and its hunk's buttons: {:?}", texts(&h));
    let idle = |h: &Harness| h.app.model.git.repos_busy() == 0;
    // "two" -> "TWO" picked, staged alone.
    h.click(h.at_exact("two"));
    h.click(h.at_exact("TWO"));
    assert!(h.wait_for(5.0, |h| h.has("2 lines picked") && h.has("Stage 2 lines")), "{:?}", texts(&h));
    h.click(h.at_exact("Stage 2 lines"));
    assert!(h.wait_for(15.0, |h| idle(h) && out(&dir, &["diff", "--cached"]).contains("+TWO")), "staged: {}", out(&dir, &["diff", "--cached"]));
    let staged = out(&dir, &["diff", "--cached"]);
    assert!(!staged.contains("FOUR"), "only those lines: {staged}");
    assert_eq!(out(&dir, &["show", ":a.txt"]), "one\nTWO\nthree\nfour\nfive\n");
    // The rest, in the work tree's diff still: discarded at a second press.
    // (Its diff read again first: a press is on what git has now.)
    let settled = |h: &Harness| h.app.win.editor.tabs.iter().filter_map(|f| f.diff.as_ref()).all(|d| d.settled());
    let toasts = |h: &Harness| h.app.win.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    assert!(h.wait_for(15.0, |h| idle(h) && settled(h) && h.has("FOUR") && h.shows("+1") && h.has("Discard hunk\u{2026}")), "the rest: {:?}", texts(&h));
    h.click(h.at_exact("Discard hunk\u{2026}"));
    assert!(h.wait_for(5.0, |h| h.has("Discard: press again")), "armed");
    assert!(std::fs::read_to_string(dir.join("a.txt")).unwrap().contains("FOUR"), "not yet");
    h.click(h.at_exact("Discard: press again"));
    assert!(h.wait_for(15.0, |h| idle(h) && !std::fs::read_to_string(dir.join("a.txt")).unwrap().contains("FOUR")), "discarded: {:?} {:?} {:?}", std::fs::read_to_string(dir.join("a.txt")), toasts(&h), texts(&h));
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap().replace("\r\n", "\n"), "one\nTWO\nthree\nfour\nfive\n", "the staged line kept");
    // The staged diff: unstaged by its hunk.
    h.app.open_diff("local", &root, crate::diffview::DiffSpec::Staged(vec!["a.txt".into()]), false);
    // (Its buttons wait too while a diff is read again.)
    assert!(h.wait_for(15.0, |h| idle(h) && settled(h) && h.has("TWO") && h.has("Unstage hunk")), "{:?}", texts(&h));
    // (Being read again, as it is now and then, moves nothing: a press
    // whose button moved before its release was lost.)
    for w in [1200.0, 1100.0, 1000.0, 900.0, 800.0, 1200.0] {
        h.size.x = w;
        h.frames(5);
        let at = [false, true].map(|on| {
            for f in h.app.win.editor.tabs.iter_mut().filter_map(|f| f.diff.as_mut()) {
                f.set_loading(on);
            }
            h.frames(2);
            h.find("Unstage hunk").map(|r| r.min)
        });
        assert_eq!(at[0], at[1], "{w} wide");
        for f in h.app.win.editor.tabs.iter_mut().filter_map(|f| f.diff.as_mut()) {
            f.set_loading(false);
        }
    }
    h.frames(3);
    h.click(h.at_exact("Unstage hunk"));
    assert!(h.wait_for(15.0, |h| idle(h) && out(&dir, &["diff", "--cached"]).is_empty()), "unstaged: {} {:?} settled {} {:?}", out(&dir, &["diff", "--cached"]), toasts(&h), settled(&h), texts(&h));
    assert!(out(&dir, &["diff"]).contains("+TWO"), "kept in the work tree");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A diff tab: Ctrl+F finds in its lines (n of m, Enter to the next, Esc
/// closes); a drag selects the text of the side it began on, Ctrl+C and
/// the menu's Copy copy it without signs or line numbers; a click lets it
/// go and still picks a line to stage.
#[test]
fn diff_tab_finds_selects_and_copies() {
    let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
    let dir = std::env::temp_dir().join(format!("weft-diffsel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    if !git(&dir, &["init", "-q"]) {
        return; // no git here
    }
    for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")] {
        git(&dir, &["config", k, v]);
    }
    std::fs::write(dir.join("a.txt"), "alpha one\nbeta two\ngamma three\n").unwrap();
    assert!(git(&dir, &["add", "-A"]) && git(&dir, &["commit", "-q", "-m", "first"]));
    std::fs::write(dir.join("a.txt"), "alpha one\nbeta TWO\ngamma three\nbeta four\n").unwrap();
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.open_diff("local", &root, crate::diffview::DiffSpec::Work(vec!["a.txt".into()]), false);
    let texts = |h: &Harness| h.texts.iter().map(|t| t.0.clone()).take(80).collect::<Vec<_>>();
    assert!(h.wait_for(15.0, |h| h.has("beta TWO") && h.has("beta four")), "{:?}", texts(&h));
    // Find: three lines with "beta" (the removed one too), Enter the next.
    h.click(h.at_exact("alpha one"));
    h.key(Key::F, Modifiers::COMMAND);
    h.type_text("BETA");
    assert!(h.wait_for(2.0, |h| h.has("1/3")), "{:?}", texts(&h));
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(2.0, |h| h.has("2/3")), "{:?}", texts(&h));
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.wait_for(2.0, |h| !h.has("2/3")), "closed: {:?}", texts(&h));
    assert!(h.app.win.editor.tabs.iter().filter_map(|f| f.diff.as_ref()).all(|d| d.find.is_none()), "its bar gone");
    // Esc in the view (a row clicked) closes the bar too; the arrows
    // scroll it, not moving the keyboard to the tool bar's boxes.
    h.click(h.at_exact("alpha one"));
    h.key(Key::F, Modifiers::COMMAND);
    assert!(h.wait_for(2.0, |h| h.has("1/3")), "{:?}", texts(&h));
    h.click(h.at_exact("alpha one"));
    h.key(Key::ArrowUp, Modifiers::NONE);
    h.key(Key::Space, Modifiers::NONE);
    assert!(!h.app.model.settings.diff.ignore_space && !h.app.model.settings.diff.whole_file, "no box pressed");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.wait_for(2.0, |h| !h.has("1/3")), "closed from the view: {:?}", texts(&h));
    // A drag from "beta TWO" to the end of "gamma three": their text alone.
    let (a, b) = (h.find("beta TWO").unwrap(), h.find("gamma three").unwrap());
    h.drag(egui::pos2(a.left() + 1.0, a.center().y), egui::pos2(b.right() - 1.0, b.center().y));
    h.copied = None;
    h.key(Key::C, Modifiers::CTRL);
    assert_eq!(h.copied.as_deref(), Some("beta TWO\ngamma three"));
    // The menu's Copy the same; its Copy line the line right-clicked.
    h.copied = None;
    h.right_click(h.at_exact("beta four"));
    h.click(h.at_exact("Copy"));
    assert_eq!(h.copied.as_deref(), Some("beta TWO\ngamma three"));
    // Find opened again goes from the selection: "beta TWO", the second
    // (it went to the first in the diff).
    h.key(Key::F, Modifiers::COMMAND);
    assert!(h.wait_for(2.0, |h| h.has("2/3")), "from the selection: {:?}", texts(&h));
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    h.copied = None;
    h.right_click(h.at_exact("beta four"));
    h.click(h.at_exact("Copy line"));
    assert_eq!(h.copied.as_deref(), Some("beta four"));
    // A click lets the selection go and picks the line, as before.
    h.click(h.at_exact("beta four"));
    assert!(h.wait_for(2.0, |h| h.has("1 line picked")), "{:?}", texts(&h));
    h.copied = None;
    h.key(Key::C, Modifiers::CTRL);
    assert_eq!(h.copied, None, "nothing selected");
    // Side by side: the side the drag began on (the new), not the old.
    h.app.model.settings.diff.side_by_side = true;
    h.frames(3);
    let r = h.find("beta TWO").unwrap();
    h.drag(egui::pos2(r.left() + 1.0, r.center().y), egui::pos2(r.right() - 1.0, r.center().y + 2.0));
    h.copied = None;
    h.key(Key::C, Modifiers::CTRL);
    assert_eq!(h.copied.as_deref(), Some("beta TWO"));
    // A long diff: the middle button's drag moves the view; with "drag
    // scrolls" the left one does, selecting nothing.
    h.app.model.settings.diff.side_by_side = false;
    let long: String = (0..150).map(|i| format!("row {i:03}\n")).collect();
    std::fs::write(dir.join("a.txt"), format!("alpha one\nbeta TWO\ngamma three\nbeta four\n{long}")).unwrap();
    let i = h.app.win.editor.tabs.iter().position(|f| f.diff.is_some()).unwrap();
    h.app.ask_diff(i);
    assert!(h.wait_for(15.0, |h| h.has("row 010") && !h.has("row 140")), "{:?}", texts(&h));
    let mid = |h: &mut Harness, from: egui::Pos2, to: egui::Pos2| {
        h.frame(vec![Event::PointerMoved(from)]);
        h.frame(vec![h.button(from, egui::PointerButton::Middle, true)]);
        for k in 1..=8 {
            h.frame(vec![Event::PointerMoved(from + (to - from) * k as f32 / 8.0)]);
        }
        h.frame(vec![h.button(to, egui::PointerButton::Middle, false)]);
        h.frames(2);
    };
    let top = h.find("row 001").unwrap().center();
    let up = egui::pos2(top.x, top.y - 0.0);
    let r = h.find("row 015").unwrap().center();
    mid(&mut h, r, up);
    assert!(h.wait_for(2.0, |h| !h.has("row 001")), "moved by the middle button: {:?}", texts(&h));
    h.app.model.settings.diff.drag_scrolls = true;
    h.frames(2);
    // (Twice: once may stop short of the top, by the rows' height.)
    for _ in 0..2 {
        let rows: Vec<egui::Pos2> = h.texts.iter().filter(|t| t.0.starts_with("row ")).map(|t| t.1.center()).collect();
        h.drag(rows[1], rows[rows.len() - 2]);
        h.frames(2);
    }
    assert!(h.wait_for(2.0, |h| h.has("row 001")), "moved back by the left button: {:?}", texts(&h));
    h.copied = None;
    h.key(Key::C, Modifiers::CTRL);
    assert_eq!(h.copied, None, "nothing selected by it");
    // The editor split, both halves showing it: the find bar is the
    // focused one's, what is typed goes in once.
    h.app.model.settings.diff.drag_scrolls = false;
    h.command("split_editor_right");
    h.frames(3);
    assert_eq!(h.texts.iter().filter(|t| t.0 == "row 001").count(), 2, "shown twice: {:?}", texts(&h));
    h.click(h.at_exact("row 001"));
    h.key(Key::F, Modifiers::COMMAND);
    h.type_text("row 00");
    assert!(h.wait_for(2.0, |h| h.has("1/10")), "{:?}", texts(&h));
    let q = h.app.win.editor.tabs.iter().find_map(|f| f.diff.as_ref()?.find.as_ref().map(|f| f.query.clone()));
    assert_eq!(q.as_deref(), Some("row 00"));
    assert_eq!(h.texts.iter().filter(|t| t.0 == "1/10").count(), 1, "one find bar");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Diff tabs: a click in the Git tab shows a file's diff in one preview tab
/// (two files of one name each shown, not mixed up); "keep open" keeps it,
/// the next click opening another; a file staged whole, its diff follows it
/// as staged.
#[test]
fn diff_tabs_preview_keep_and_follow() {
    let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
    let dir = std::env::temp_dir().join(format!("weft-difftabs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("a")).unwrap();
    std::fs::create_dir_all(dir.join("b")).unwrap();
    if !git(&dir, &["init", "-q"]) {
        return; // no git here
    }
    for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
        git(&dir, &["config", k, v]);
    }
    std::fs::write(dir.join("a/mod.rs"), "one\n").unwrap();
    std::fs::write(dir.join("b/mod.rs"), "two\n").unwrap();
    assert!(git(&dir, &["add", "-A"]) && git(&dir, &["commit", "-q", "-m", "first"]));
    std::fs::write(dir.join("a/mod.rs"), "one A\n").unwrap();
    std::fs::write(dir.join("b/mod.rs"), "two B\n").unwrap();
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    h.app.win.side.tab = crate::app::SideTab::Git;
    assert!(h.wait_for(20.0, |h| h.shows("Changes (2)")), "listed");
    let tabs = |h: &Harness| h.app.win.editor.tabs.iter().filter_map(|f| f.diff.as_ref().map(|d| d.spec.title())).collect::<Vec<_>>();
    h.click(h.at_exact("a/mod.rs"));
    assert!(h.wait_for(10.0, |h| h.has("one A")), "a's diff");
    h.click(h.at_exact("b/mod.rs"));
    assert!(h.wait_for(10.0, |h| h.has("two B") && !h.has("one A")), "b's, in the same tab");
    assert_eq!(tabs(&h), ["Δ b/mod.rs"], "one preview tab, its whole path");
    // Kept open: the next click opens another tab.
    h.click(h.at("keep open"));
    h.frames(1);
    h.click(h.at_exact("a/mod.rs"));
    assert!(h.wait_for(10.0, |h| h.has("one A")), "a's again, shown");
    assert_eq!(tabs(&h), ["Δ b/mod.rs", "Δ a/mod.rs"]);
    // a staged whole: its tab follows, as staged.
    let plus = {
        let r = h.texts.iter().find(|(t, _)| t == "a/mod.rs").map(|(_, r)| *r).unwrap();
        h.texts.iter().filter(|(t, m)| t == "+" && (m.center().y - r.center().y).abs() < 6.0).map(|(_, m)| m.center()).next().unwrap()
    };
    h.click(plus);
    assert!(h.wait_for(15.0, |h| tabs(h).contains(&"Δ a/mod.rs (staged)".to_string()) && h.has("one A")), "followed: {:?}", tabs(&h));
    // The list's keys, once clicked in: ↑ shows the file above (a, staged),
    // Enter opens it, Space unstages it.
    let shown = |h: &Harness| h.app.win.editor.tabs.get(h.app.win.editor.active).and_then(|f| f.diff.as_ref().map(|d| d.spec.title()));
    h.click(h.at_exact("b/mod.rs"));
    assert!(h.wait_for(10.0, |h| shown(h).as_deref() == Some("Δ b/mod.rs")), "b's: {:?}", shown(&h));
    h.key(Key::ArrowUp, Modifiers::NONE);
    assert!(h.wait_for(10.0, |h| shown(h).as_deref() == Some("Δ a/mod.rs (staged)")), "↑: a's: {:?}", shown(&h));
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(10.0, |h| h.app.win.editor.tabs.iter().any(|t| t.diff.is_none() && h.app.model.docs[t.doc].path.ends_with("a/mod.rs"))), "Enter: the file opened");
    h.click(h.at_exact("b/mod.rs"));
    h.key(Key::ArrowUp, Modifiers::NONE);
    assert!(h.wait_for(10.0, |h| shown(h).as_deref() == Some("Δ a/mod.rs (staged)")));
    // Shift+Space is not Space.
    h.key(Key::Space, Modifiers::SHIFT);
    h.frames(3);
    assert!(h.app.model.git.repos_busy() == 0, "nothing run");
    h.key(Key::Space, Modifiers::NONE);
    let staged = |d: &std::path::Path| std::process::Command::new("git").arg("-C").arg(d).args(["diff", "--cached", "--name-only"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    assert!(h.wait_for(15.0, |_| staged(&dir).trim().is_empty()), "Space: unstaged: {}", staged(&dir));
    // Esc lets the list go: Space is no longer its.
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(1);
    assert!(h.ctx.memory(|m| m.focused()).is_none(), "let go");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Git tab's Branches: branches, a remote's, tags and stashes listed;
/// a branch checked out and renamed from its menu; the changes stashed and
/// popped back; a tag deleted at a second press; a branch shown in the Log.
#[test]
fn the_branches_section_checks_out_renames_stashes_and_deletes() {
    let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
    let out = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("weft-refs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    if !git(&dir, &["init", "-q", "-b", "main"]) {
        return; // no git here (or one too old for -b)
    }
    for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false"), ("tag.gpgsign", "false")] {
        git(&dir, &["config", k, v]);
    }
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    assert!(git(&dir, &["add", "a.txt"]) && git(&dir, &["commit", "-q", "-m", "first commit"]));
    assert!(git(&dir, &["branch", "side"]) && git(&dir, &["tag", "v1"]) && git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]));
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    h.app.win.side.tab = crate::app::SideTab::Git;
    assert!(h.wait_for(20.0, |h| h.has("Branches")), "the Git tab");
    h.click(h.at_exact("Branches"));
    let texts = |h: &Harness| h.texts.iter().map(|t| t.0.clone()).take(80).collect::<Vec<_>>();
    assert!(h.wait_for(15.0, |h| h.has("Branches \u{00b7} 2") && h.has("\u{25cf} main") && h.has("side") && h.has("origin/main") && h.has("v1") && h.has("Stashes \u{00b7} 0")), "listed: {:?}", texts(&h));
    let said = |h: &Harness| h.app.win.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    let idle = |h: &Harness| h.app.model.git.repos_busy() == 0;
    // Checked out from its menu.
    h.right_click(h.at_exact("side"));
    assert!(h.wait_for(5.0, |h| h.has("Check out")), "its menu");
    h.click(h.at_exact("Check out"));
    assert!(h.wait_for(15.0, |_| out(&dir, &["rev-parse", "--abbrev-ref", "HEAD"]) == "side"), "checked out: {:?}", said(&h));
    assert!(h.wait_for(15.0, |h| h.has("\u{25cf} side") && idle(h)), "the list follows: {:?}", texts(&h));
    // Renamed in its place.
    h.right_click(h.at_exact("main"));
    assert!(h.wait_for(5.0, |h| h.has("Rename\u{2026}")));
    h.click(h.at_exact("Rename\u{2026}"));
    assert!(h.wait_for(5.0, |h| h.has("Rename") && h.has("Cancel")), "its new name asked");
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("trunk");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(15.0, |_| out(&dir, &["branch", "--list", "trunk"]).contains("trunk")), "renamed: {} {:?}", out(&dir, &["branch"]), said(&h));
    assert!(h.wait_for(15.0, |h| h.has("trunk") && !h.has("main") && idle(h)), "{:?}", texts(&h));
    // The changes stashed with what they are, then popped back.
    std::fs::write(dir.join("a.txt"), "one\nhalf\n").unwrap();
    h.app.git_refresh("local", &root);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while h.app.git_status_at("local", &root).is_none_or(|v| v.status.files.is_empty()) {
        assert!(std::time::Instant::now() < deadline, "the change seen");
        std::thread::sleep(std::time::Duration::from_millis(50));
        h.frames(1);
    }
    h.click(h.at("what it is (optional)"));
    h.type_text("half done");
    h.frames(2);
    h.click(h.at_exact("Stash changes"));
    assert!(h.wait_for(15.0, |h| out(&dir, &["stash", "list"]).contains("half done") && idle(h)), "stashed: {:?}", said(&h));
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap().replace("\r\n", "\n"), "one\n", "put away");
    assert!(h.wait_for(15.0, |h| h.has("Stashes \u{00b7} 1") && h.has("On side: half done") && idle(h)), "{:?}", texts(&h));
    // Another put away in a terminal meanwhile (its number now 0, ours 1,
    // the list here not read again): ours is the one popped.
    std::fs::write(dir.join("b.txt"), "other\n").unwrap();
    assert!(git(&dir, &["stash", "push", "-q", "--include-untracked", "-m", "other"]));
    h.right_click(h.at_exact("On side: half done"));
    assert!(h.wait_for(5.0, |h| h.has("Pop")));
    h.click(h.at_exact("Pop"));
    assert!(h.wait_for(15.0, |h| !out(&dir, &["stash", "list"]).contains("half done") && idle(h)), "popped: {:?}", said(&h));
    assert!(out(&dir, &["stash", "list"]).contains("On side: other"), "the other one kept: {}", out(&dir, &["stash", "list"]));
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap().replace("\r\n", "\n"), "one\nhalf\n", "back");
    assert!(h.wait_for(15.0, |h| h.has("Stashes \u{00b7} 1") && h.has("On side: other") && idle(h)), "{:?}", texts(&h));
    // A tag deleted: the first press only arms it.
    h.right_click(h.at_exact("v1"));
    assert!(h.wait_for(5.0, |h| h.has("Delete tag\u{2026}")));
    h.click(h.at_exact("Delete tag\u{2026}"));
    assert!(h.wait_for(5.0, |h| h.has("Delete tag: press again")), "armed, the menu still open");
    assert!(out(&dir, &["tag"]).contains("v1"), "not yet");
    h.click(h.at_exact("Delete tag: press again"));
    assert!(h.wait_for(15.0, |_| !out(&dir, &["tag"]).contains("v1")), "deleted: {:?}", said(&h));
    assert!(h.wait_for(15.0, |h| !h.has("v1") && idle(h)));
    // Shown in the Log: that branch's commits only.
    h.right_click(h.at_exact("trunk"));
    assert!(h.wait_for(5.0, |h| h.has("Show in the Log")));
    h.click(h.at_exact("Show in the Log"));
    assert!(h.wait_for(15.0, |h| h.has("Branches: trunk") && h.shows("first commit")), "{:?}", texts(&h));
    // Thousands of tags: listed all, drawn only as far as in sight.
    let head = out(&dir, &["rev-parse", "HEAD"]);
    let refs: String = (0..2000).map(|i| format!("create refs/tags/t{i:04} {head}\n")).collect();
    let mut child = std::process::Command::new("git").arg("-C").arg(&dir).args(["update-ref", "--stdin"]).stdin(std::process::Stdio::piped()).spawn().unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), refs.as_bytes()).unwrap();
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    h.click(h.at_exact("Branches"));
    h.app.refs_ask("local", &root);
    assert!(h.wait_for(15.0, |h| h.has("Tags \u{00b7} 2000") && h.has("t0000")), "{:?}", texts(&h));
    h.frames(2);
    let drawn = h.app.win.git.refs.values().map(|v| v.drawn).sum::<usize>();
    assert!((1..200).contains(&drawn), "drawn in sight only: {drawn} rows");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Git tab's History: the log with its branches and tags, found by
/// its message; a commit clicked shows its changes in a tab and opens
/// under its row told whole (its body, who, the files it changed: one
/// clicked, its changes alone; its parent as a link), folded by a click
/// again, its ✕ or ←, opened by →, left open by a double-click; its menu
/// makes a branch there.
#[test]
fn the_history_finds_and_shows_commits() {
    let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
    let out = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("weft-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    if !git(&dir, &["init", "-q", "-b", "main"]) {
        return; // no git here (or one too old for -b)
    }
    for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
        git(&dir, &["config", k, v]);
    }
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    assert!(git(&dir, &["add", "a.txt"]) && git(&dir, &["commit", "-q", "-m", "first commit"]));
    assert!(git(&dir, &["checkout", "-q", "-b", "side"]));
    std::fs::write(dir.join("b.txt"), "side\n").unwrap();
    assert!(git(&dir, &["add", "b.txt"]) && git(&dir, &["commit", "-q", "-m", "on the side"]));
    assert!(git(&dir, &["checkout", "-q", "main"]));
    std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    assert!(git(&dir, &["commit", "-q", "-am", "the needle commit", "-m", "why: the body says it"]));
    assert!(git(&dir, &["merge", "-q", "--no-edit", "side"]) && git(&dir, &["tag", "v1"]));
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    h.app.win.side.tab = crate::app::SideTab::Git;
    assert!(h.wait_for(20.0, |h| h.has("Log")), "the Git tab");
    h.click(h.at_exact("Log"));
    assert!(h.wait_for(15.0, |h| h.shows("the needle commit") && h.shows("on the side") && h.shows("first commit")), "the log: {:?}", h.texts.iter().map(|t| &t.0).take(60).collect::<Vec<_>>());
    assert!(h.has("● main") && h.has("v1"), "the branch checked out and the tag");
    // Branches chosen: the side branch's commits only (not main's own).
    h.click(h.at("Branches: current"));
    assert!(h.wait_for(5.0, |h| h.has("Remote branches") || h.has("Tags")), "the branches and tags: {:?}", h.texts.iter().map(|t| &t.0).take(60).collect::<Vec<_>>());
    // (The menu's: under its "Branches", not the log's badge of that name.)
    let under = h.texts.iter().filter(|t| t.0 == "Branches").map(|t| t.1.bottom()).fold(f32::MIN, f32::max);
    let tick = h.texts.iter().filter(|t| t.0 == "side" && t.1.top() >= under).min_by(|a, b| a.1.top().total_cmp(&b.1.top())).unwrap().1.center();
    h.click(tick);
    assert!(h.wait_for(15.0, |h| h.shows("on the side") && !h.shows("the needle commit")), "the side branch alone");
    assert!(h.has("Branches: side"));
    // By keys: opened, its search has them; nothing found is said; Enter
    // unticks the one found.
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(1);
    h.click(h.at("Branches: side"));
    h.frames(2);
    h.type_text("zzz");
    h.frames(1);
    assert!(h.shows("no branch or tag matches"));
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("side");
    h.frames(1);
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(15.0, |h| h.has("Branches: current") && h.shows("the needle commit")), "unticked by Enter");
    // And back to the one checked out.
    h.click(h.at("the one checked out"));
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.wait_for(15.0, |h| h.shows("the needle commit") && h.has("Branches: current")), "the one checked out again");
    // The list's keys, once clicked in: ↓ the next commit, its changes shown.
    h.click(h.at("the needle commit"));
    let sel = |h: &Harness| h.app.win.git.history.values().next().and_then(|x| x.selected.clone());
    let needle = sel(&h);
    h.key(Key::ArrowDown, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| sel(h).is_some() && sel(h) != needle), "↓: the next commit");
    h.key(Key::ArrowUp, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| sel(h) == needle), "↑: back");
    // Found by its message as typed (no Enter), the words in any order.
    h.click(h.at("words in the commit message"));
    h.type_text("commit needle");
    assert!(h.wait_for(15.0, |h| h.shows("the needle commit") && !h.shows("first commit")), "found as typed, any order");
    // By a path typed whole, as copied (on Windows with \): the work tree's.
    let whole = dir.join("b.txt").display().to_string();
    h.app.win.git.history.values_mut().next().unwrap().find = weft_core::gitlog::Find::Path;
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text(&whole);
    assert!(h.wait_for(15.0, |h| h.shows("on the side") && !h.shows("the needle commit") && !h.shows("first commit")), "by the path {whole}: {:?}", h.app.win.git.history.values().next().map(|x| x.error.clone()));
    // Content (git log -S, the whole history read): on Enter only.
    h.app.win.git.history.values_mut().next().unwrap().find = weft_core::gitlog::Find::Content;
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("two");
    h.frames(40);
    assert!(h.shows("on the side") && !h.shows("the needle commit"), "not asked while typed");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(15.0, |h| h.shows("the needle commit") && !h.shows("on the side")), "Enter: found");
    h.click(h.at_exact("two"));
    h.app.win.git.history.values_mut().next().unwrap().find = weft_core::gitlog::Find::Message;
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("needle");
    assert!(h.wait_for(15.0, |h| h.shows("the needle commit") && !h.shows("first commit")), "found");
    // Its changes, in a tab.
    let row = h.at("the needle commit");
    h.click(row);
    assert!(h.wait_for(15.0, |h| h.app.win.editor.tabs.iter().any(|f| f.diff.as_ref().is_some_and(|d| matches!(d.spec, crate::diffview::DiffSpec::Commit { .. }) && !d.files.is_empty())) && h.has("two")), "its diff");
    // Told whole under its row: its body, who, the file it changed, copy
    // buttons.
    let shown = |h: &Harness| {
        h.app.win.editor.tabs.iter().find_map(|f| match f.diff.as_ref().map(|d| &d.spec) {
            Some(crate::diffview::DiffSpec::Commit { rev, paths }) => Some((rev.clone(), paths.clone())),
            _ => None,
        })
    };
    let needle_hash = out(&dir, &["rev-parse", "HEAD^1"]).trim().to_string();
    let told = |h: &Harness| h.shows("why: the body says it") && h.shows("weft test <t@example.com>") && h.has("1 file changed") && h.has("Copy message") && h.has("a.txt");
    // (It was the one selected, by the keys, its details open: clicked
    // again, they fold; clicked once more, they open.)
    assert!(h.wait_for(5.0, |h| !h.shows("why: the body says it")), "folded by a click on the one selected");
    h.click(h.at("the needle commit"));
    assert!(h.wait_for(15.0, told), "the commit told whole: {:?}", h.texts.iter().map(|t| &t.0).take(80).collect::<Vec<_>>());
    assert_eq!(shown(&h), Some((needle_hash.clone(), Vec::new())));
    // Under its row, above the rows after it.
    let (row_y, body_y) = (h.find("the needle commit").unwrap().top(), h.find("why: the body says it").unwrap().top());
    assert!(body_y > row_y, "under its row: {row_y} {body_y}");
    // A file in it: that file's changes alone.
    h.click(h.at_exact("a.txt"));
    assert!(h.wait_for(15.0, |h| shown(h) == Some((needle_hash.clone(), vec!["a.txt".to_string()]))), "the file's changes: {:?}", shown(&h));
    // Its parent (not in the list found): its changes.
    let parent = out(&dir, &["rev-parse", "HEAD^1^"]).trim().to_string();
    h.click(h.at_exact(&parent[..7]));
    assert!(h.wait_for(15.0, |h| shown(h).is_some_and(|s| s.0 == parent)), "the parent's changes: {:?}", shown(&h));
    // Its ✕: folded.
    h.click(h.at_exact("\u{2715}"));
    assert!(h.wait_for(5.0, |h| !h.shows("why: the body says it")), "folded by its ✕");
    h.click(h.at("the needle commit"));
    assert!(h.wait_for(5.0, told), "shown again");
    // By keys, the list having them (a click in it): ← folds, → opens.
    h.key(Key::ArrowLeft, Modifiers::NONE);
    assert!(h.wait_for(5.0, |h| !h.shows("why: the body says it")), "← folds");
    h.key(Key::ArrowRight, Modifiers::NONE);
    assert!(h.wait_for(5.0, told), "→ opens");
    // A double-click on the one open: its details left open (its first
    // click's folding undone).
    h.double_click(h.at("the needle commit"));
    h.frames(3);
    assert!(h.wait_for(5.0, told), "the details still open after a double-click");
    // A branch made there (each step waited for: the diff tab opening
    // moves the list; a failure says git's own words).
    let said = |h: &Harness| h.app.win.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    h.frames(2);
    h.right_click(h.at("the needle commit"));
    assert!(h.wait_for(5.0, |h| h.has("New branch here…")), "its menu");
    h.click_text("New branch here…");
    assert!(h.wait_for(5.0, |h| h.app.win.git.naming.is_some()), "the name asked");
    h.type_text("from-needle");
    assert!(h.wait_for(5.0, |h| h.app.win.git.naming.as_ref().is_some_and(|n| n.name == "from-needle")), "typed");
    h.click_text("Create");
    assert!(h.wait_for(15.0, |_| out(&dir, &["rev-parse", "--verify", "-q", "refs/heads/from-needle"]).trim().len() >= 40), "made: {} said {:?}", out(&dir, &["branch"]), said(&h));
    // The branch checked out: the log is read again (HEAD moved), and
    // shows it.
    assert!(h.wait_for(15.0, |h| h.has("● from-needle") && h.shows("the needle commit") && h.app.model.git.repos_busy() == 0), "the log follows: {:?}", h.texts.iter().map(|t| &t.0).take(40).collect::<Vec<_>>());
    h.frames(2);
    // A name git would take for an option: not made.
    h.right_click(h.at("the needle commit"));
    assert!(h.wait_for(5.0, |h| h.has("New tag here…")), "its menu again: {:?}", h.texts.iter().map(|t| &t.0).take(40).collect::<Vec<_>>());
    h.click_text("New tag here…");
    assert!(h.wait_for(5.0, |h| h.app.win.git.naming.is_some()));
    h.type_text("--force");
    h.frames(2);
    assert!(h.shows("does not start with -"), "said");
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.win.git.naming.is_none(), "Esc closes it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// git's harder cases: another repository in a folder, +'d, is taken back
/// (not staged as a bare commit); a file added with -N, discarded, is
/// untracked again with its text kept (checkout would empty it); a merge
/// in progress is said, and Abort (pressed twice) backs out of it; a
/// detached HEAD says its commit.
#[test]
fn git_harder_cases() {
    let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
    let out = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("weft-git2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inner")).unwrap();
    let init = |d: &std::path::Path| {
        let ok = git(d, &["init", "-q"]);
        for (k, v) in [("user.name", "weft test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
            git(d, &["config", k, v]);
        }
        ok
    };
    if !init(&dir) {
        return; // no git here
    }
    std::fs::write(dir.join("a.txt"), "base\n").unwrap();
    assert!(git(&dir, &["add", "a.txt"]) && git(&dir, &["commit", "-q", "-m", "first"]));
    assert!(init(&dir.join("inner")));
    std::fs::write(dir.join("inner/x.txt"), "x\n").unwrap();
    assert!(git(&dir.join("inner"), &["add", "-A"]) && git(&dir.join("inner"), &["commit", "-q", "-m", "inner"]));
    std::fs::write(dir.join("n.rs"), "keep me\n").unwrap();
    assert!(git(&dir, &["add", "-N", "n.rs"]));
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "sidebar": true, "follow_cwd": false}));
    let root = dir.display().to_string().replace('\\', "/");
    h.app.win.side.tab = crate::app::SideTab::Files;
    h.app.set_root("local", &root);
    h.app.win.side.tab = crate::app::SideTab::Git;
    assert!(h.wait_for(20.0, |h| h.shows("Untracked (1)") && h.shows("Changes (1)")), "listed: {:?}", h.texts.iter().map(|t| &t.0).take(40).collect::<Vec<_>>());
    let button = |h: &Harness, name: &str, label: &str| {
        let r = h.texts.iter().find(|(t, _)| t == name).map(|(_, r)| *r)?;
        h.texts.iter().filter(|(t, m)| t == label && (m.center().y - r.center().y).abs() < 6.0).map(|(_, m)| m.center()).next()
    };
    // The other repository: +'d, taken back.
    let p = button(&h, "inner/", "+").expect("+ for the folder");
    h.click(p);
    assert!(h.wait_for(15.0, |h| h.app.win.toasts.iter().any(|t| t.text.contains("is another git repository")) && h.app.model.git.repos_busy() == 0 && !out(&dir, &["ls-files", "-s"]).contains("inner")), "taken back: {} {:?}", out(&dir, &["ls-files", "-s"]), h.app.win.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>());
    // The file added with -N: untracked again, kept.
    assert!(h.wait_for(10.0, |h| h.app.model.git.repos_busy() == 0 && h.shows("Untracked (1)") && button(h, "n.rs", "↶").is_some()), "settled");
    let u = button(&h, "n.rs", "↶").expect("discard");
    h.click(u);
    assert!(h.wait_for(3.0, |h| button(h, "n.rs", "Discard?").is_some()), "asked first: {:?}", h.texts.iter().map(|t| &t.0).take(40).collect::<Vec<_>>());
    let u = button(&h, "n.rs", "Discard?").unwrap();
    h.click(u);
    assert!(h.wait_for(10.0, |h| h.shows("Untracked (2)")), "untracked again");
    assert_eq!(std::fs::read_to_string(dir.join("n.rs")).unwrap().replace("\r\n", "\n"), "keep me\n", "its text kept");
    // A merge with a conflict, made in a terminal.
    let _ = std::fs::remove_dir_all(dir.join("inner"));
    let _ = std::fs::remove_file(dir.join("n.rs"));
    assert!(git(&dir, &["checkout", "-q", "-b", "other"]));
    std::fs::write(dir.join("a.txt"), "theirs\n").unwrap();
    assert!(git(&dir, &["commit", "-q", "-am", "theirs"]) && git(&dir, &["checkout", "-q", "-"]));
    std::fs::write(dir.join("a.txt"), "ours\n").unwrap();
    assert!(git(&dir, &["commit", "-q", "-am", "ours"]));
    assert!(!git(&dir, &["merge", "-q", "other"]), "a conflict");
    let top = h.app.git_status_at("local", &root).unwrap().top;
    h.app.git_refresh("local", &top);
    assert!(h.wait_for(15.0, |h| h.shows("merge in progress") && h.shows("Conflicts (1)")), "said");
    h.click(h.at_exact("Abort"));
    h.frames(2);
    h.click(h.at_exact("Abort?"));
    assert!(h.wait_for(15.0, |h| !h.shows("merge in progress") && h.shows("nothing changed")), "backed out");
    assert!(!dir.join(".git/MERGE_HEAD").exists());
    // A detached HEAD: its commit.
    assert!(git(&dir, &["checkout", "-q", "--detach", "HEAD"]));
    let short: String = out(&dir, &["rev-parse", "--short=7", "HEAD"]).trim().to_string();
    h.app.git_refresh("local", &top);
    assert!(h.wait_for(15.0, |h| h.shows(&format!("detached at {short}"))), "its commit");
    // A cherry-pick of two commits stopped at the first's conflict:
    // resolved, Continue applies the second too (a commit alone left it).
    assert!(git(&dir, &["checkout", "-q", "-b", "picks"]));
    std::fs::write(dir.join("a.txt"), "picked\n").unwrap();
    assert!(git(&dir, &["commit", "-q", "-am", "pick one"]));
    std::fs::write(dir.join("b.txt"), "two\n").unwrap();
    assert!(git(&dir, &["add", "b.txt"]) && git(&dir, &["commit", "-q", "-m", "pick two"]));
    let (one, two) = (out(&dir, &["rev-parse", "HEAD~1"]).trim().to_string(), out(&dir, &["rev-parse", "HEAD"]).trim().to_string());
    assert!(git(&dir, &["checkout", "-q", "--detach", &short]));
    std::fs::write(dir.join("a.txt"), "here\n").unwrap();
    assert!(git(&dir, &["commit", "-q", "-am", "here"]));
    assert!(!git(&dir, &["cherry-pick", &one, &two]), "a conflict on the first");
    h.app.git_refresh("local", &top);
    assert!(h.wait_for(15.0, |h| h.shows("cherry-pick in progress") && h.shows("Conflicts (1)")), "said");
    std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
    let p = button(&h, "a.txt", "+").expect("+ for the conflict");
    h.click(p);
    assert!(h.wait_for(15.0, |h| !h.shows("Conflicts (") && h.app.model.git.repos_busy() == 0), "resolved");
    h.click(h.at_exact("Continue"));
    assert!(h.wait_for(15.0, |h| !h.shows("in progress") && h.app.model.git.repos_busy() == 0), "done: {:?}", h.app.win.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>());
    assert!(dir.join("b.txt").exists() && out(&dir, &["log", "--oneline", "-3"]).contains("pick two"), "the second applied too: {}", out(&dir, &["log", "--oneline", "-3"]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The log viewer follows a log as it grows (only what is new is read and
/// made into lines): a line that was still coming is shown whole once it
/// ends, a search keeps finding in what comes; and a tab's port with no
/// log today says so, not showing another port's.
#[test]
fn the_serial_log_viewer_follows_a_growing_log() {
    use weft_core::serial_log::Dir;
    let mut h = Harness::new(json!({}));
    h.app.open_serial("local", "COM95", 115_200);
    h.frames(2);
    let id = h.app.active_pane_id().unwrap();
    // No log for its port yet: said.
    h.app.open_serial_log(Some("COM95"));
    h.frames(2);
    assert!(h.shows("COM95: no log today yet") && h.shows("no log for today"), "said, not another port's");
    let p = h.app.model.panes.get_mut(&id).unwrap();
    p.exited = false;
    p.serial_log.as_mut().unwrap().write(Dir::Rx, b"boot one\r\nhalf a li");
    h.app.open_serial_log(Some("COM95"));
    h.frames(2);
    assert!(h.shows("boot one") && h.shows("half a li"), "what there is, the last line as far as it came");
    h.click(h.at("search lines"));
    h.type_text("line");
    h.frames(2);
    let log = h.app.model.panes.get_mut(&id).unwrap().serial_log.as_mut().unwrap();
    log.write(Dir::Rx, b"ne ended\r\nanother line\r\n");
    // (It looks again at most a 0.7 s later.)
    assert!(h.wait_for(5.0, |h| h.shows("half a line ended") && h.shows("another line")), "the rest came, found by the search");
    assert!(!h.shows("boot one") && h.shows("2 of 3 lines"), "the search still applies: {:?}", h.texts.iter().map(|t| &t.0).filter(|t| t.contains("lines")).collect::<Vec<_>>());
    // A regex that can't be read: why, said.
    h.app.model.settings.search.serial_mode = crate::editfind::MatchMode::Regex;
    h.type_text("(");
    h.frames(2);
    assert!(h.shows("the query can't be read: "), "the reason said");
}

/// A remote port open in a tab, opened again at another speed: a tab of
/// its own name, the first tab's speed not changed under it; an ended
/// serial console says it was disconnected (not "process exited").
#[test]
fn a_port_opened_again_at_another_speed_keeps_the_first() {
    use crate::host::HostKind;
    let mut h = Harness::new(json!({"profiles": [{"name": "pi", "kind": "ssh", "target": "pi"}]}));
    h.app.open_serial("pi", "/dev/ttyUSB0", 115_200);
    h.frames(2);
    let first = h.app.active_pane_id().unwrap();
    h.app.model.panes.get_mut(&first).unwrap().exited = false;
    h.app.open_serial("pi", "/dev/ttyUSB0", 9600);
    h.frames(2);
    let baud = |h: &Harness, n: &str| h.app.model.settings.profiles.iter().find(|p| p.name == n).and_then(|p| match p.kind {
        HostKind::Serial { baud, .. } => Some(baud),
        _ => None,
    });
    assert_eq!(baud(&h, "pi:/dev/ttyUSB0"), Some(115_200), "the open tab's speed kept");
    assert_eq!(baud(&h, "pi:/dev/ttyUSB0 @9600"), Some(9600), "the new one a name of its own");
    assert_eq!(h.app.model.panes[&first].host, "pi:/dev/ttyUSB0");
    // Not open any more: the same name, at the speed asked for.
    h.app.model.panes.get_mut(&first).unwrap().exited = true;
    h.app.open_serial("pi", "/dev/ttyUSB0", 57_600);
    assert_eq!(baud(&h, "pi:/dev/ttyUSB0"), Some(57_600));
    // An ended console's banner.
    h.app.focus_pane(first);
    let p = h.app.model.panes.get_mut(&first).unwrap();
    (p.held, p.spawn_error) = (false, None);
    h.frames(2);
    assert!(h.texts.iter().any(|(t, _)| t.contains("pi:/dev/ttyUSB0: disconnected (Ctrl+], or the device went away) — Enter: open again")), "{:?}", h.texts.iter().map(|t| &t.0).filter(|t| t.contains("—")).collect::<Vec<_>>());
}

/// A port a tab of this weft has open: Open asks again before a second tab
/// joins it (two readers split the data), naming the tab.
#[test]
fn a_port_open_in_this_weft_is_asked_for() {
    use crate::serial_ui::{PortInfo, SerialDialog};
    let mut h = Harness::new(json!({}));
    h.app.open_serial("local", "COM97", 115_200);
    h.frames(2);
    let first = h.app.active_pane_id().unwrap();
    // (No port here: as if it had opened.)
    h.app.model.panes.get_mut(&first).unwrap().exited = false;
    let mut d = SerialDialog::new();
    d.ports = Some(Ok(vec![PortInfo { port: "COM97".into(), desc: String::new(), holders: Vec::new() }]));
    d.port = "COM97".into();
    h.app.win.serial_dialog = Some(d);
    h.frames(2);
    assert!(h.shows("open in this weft: \"COM97\""), "listed as ours");
    let tabs = h.app.win.tabs.len();
    h.click(h.at("Open"));
    h.frames(2);
    assert!(h.app.win.serial_dialog.is_some() && h.app.win.tabs.len() == tabs, "not opened");
    assert!(h.shows("is open in this weft already, in the tab \"COM97\" (a port of this PC opens once)"), "said, naming the tab");
    // A port of this PC opens once: never a second tab for it.
    h.click(h.at("Open"));
    h.frames(2);
    assert_eq!(h.app.win.tabs.len(), tabs, "not a second time either");
    // That tab instead.
    h.app.new_tab("local", None);
    h.frames(2);
    h.click(h.at("Go to that tab"));
    h.frames(2);
    assert!(h.app.win.serial_dialog.is_none() && h.app.active_pane_id() == Some(first), "the tab that has it");
    // Typed another way (com97, \\.\COM97 on Windows): the same port.
    if cfg!(windows) {
        assert_eq!(crate::serial_ui::port_name(r"\\.\com97"), "COM97");
        assert_eq!(crate::serial_ui::port_name("com97"), "COM97");
    }
}

/// A serial console opened again (Enter after it ended): what the device
/// said stays on the screen, a line between; what an app there left on
/// (mouse reports, bracketed paste, the other screen) is off. Never opened
/// (it failed): no such line.
#[test]
fn a_serial_console_opened_again_keeps_its_screen() {
    let mut h = Harness::new(json!({}));
    h.app.open_serial("local", "COM94", 115_200);
    h.frames(2);
    let id = h.app.active_pane_id().unwrap();
    h.app.win.actions.push(crate::app::Action::Restart(id));
    h.frames(2);
    assert!(!h.shows("opened again"), "never opened: no line for it");
    {
        let p = h.app.model.panes.get_mut(&id).unwrap();
        // As if it had been open, the device in an app when it went.
        p.serial_opened = true;
        p.term.feed(&mut p.parser, b"U-Boot 2024.01 boot log\r\n\x1b[?1000h\x1b[?2004h");
        assert!(p.term.mouse_mode != 0 && p.term.bracketed_paste);
    }
    h.app.win.actions.push(crate::app::Action::Restart(id));
    h.frames(3);
    assert!(h.shows("U-Boot 2024.01 boot log") && h.shows("opened again"), "the screen kept, a line between");
    let t = &h.app.model.panes[&id].term;
    assert!(t.mouse_mode == 0 && !t.bracketed_paste, "the app's modes off");
}

/// A serial console coming back with the session is not opened by itself
/// (an opening resets many boards): it says so and opens on Enter.
#[test]
fn a_restored_serial_console_waits_to_be_opened() {
    let serial = json!({"name": "COM96", "kind": "serial", "via": "local", "port": "COM96", "baud": 9600});
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, serial], "session": [{"t": "Pane", "host": "COM96", "cwd": null}]}));
    h.frames(3);
    let id = h.app.model.panes.iter().find(|(_, p)| p.host == "COM96").map(|(id, _)| *id).expect("the session's serial tab");
    assert!(h.app.model.panes[&id].held && h.app.model.panes[&id].pty.is_none(), "not opened");
    assert!(h.shows("COM96: not opened yet (opening it may reset the board)"), "said so");
    h.app.win.actions.push(crate::app::Action::Restart(id));
    h.frames(3);
    assert!(!h.app.model.panes[&id].held, "opened on asking (no port here: it says why)");
}

/// A port of this PC another program has open (Linux /proc, macOS lsof):
/// listed with who has it, and Open asks again before joining it.
#[test]
fn a_local_port_in_use_is_named_and_asked_for() {
    use crate::serial_ui::{parse_lsof, PortInfo, SerialDialog};
    // macOS: lsof -FpcL.
    let lsof = "p812\ncminicom\nLme\nf3\np99\ncscreen\nLroot\n";
    assert_eq!(parse_lsof(lsof), vec![(812, "me".into(), "minicom".into()), (99, "root".into(), "screen".into())]);
    assert!(parse_lsof("").is_empty());
    let mut h = Harness::new(json!({}));
    let mut d = SerialDialog::new();
    d.ports = Some(Ok(vec![PortInfo { port: "COM98".into(), desc: "USB UART".into(), holders: vec![(812, "me".into(), "minicom -D COM98".into())] }]));
    d.port = "COM98".into();
    h.app.win.serial_dialog = Some(d);
    h.frames(2);
    assert!(h.shows("in use: pid 812 · me · minicom -D COM98"), "who has it");
    let tabs = h.app.win.tabs.len();
    h.click(h.at("Open"));
    h.frames(2);
    assert!(h.app.win.serial_dialog.is_some() && h.app.win.tabs.len() == tabs, "not opened yet");
    assert!(h.shows("is open in another program"), "asked");
    h.click(h.at("Open"));
    h.frames(2);
    assert!(h.app.win.serial_dialog.is_none() && h.app.win.tabs.len() == tabs + 1, "opened when pressed again");
}

/// Text dragged over, then a right click on it: the menu's Copy copies
/// it, in a text field and in the editor (egui took the right button's
/// press for a new selection, so Copy was greyed out); in the editor a
/// right click outside the selection puts the cursor there, as VS Code.
#[test]
fn a_selection_is_copied_from_the_right_click_menu() {
    use egui::TextEdit;
    let mut h = Harness::new(json!({"sidebar": true, "follow_cwd": false}));
    files_on(&mut h, &["seen.txt"]);
    // A text field (the Files filter).
    h.app.win.side.filter = "hello world".into();
    h.frames(3);
    let t = h.find("hello world").unwrap();
    h.drag(egui::pos2(t.min.x + 1.0, t.center().y), egui::pos2(t.center().x, t.center().y));
    h.copied = None;
    h.right_click(egui::pos2(t.min.x + t.width() * 0.2, t.center().y));
    h.click_text("Copy");
    h.frames(2);
    let got = h.copied.clone().unwrap_or_default();
    assert!(got.len() >= 4 && "hello world".starts_with(&got) && got.len() < 11, "what was dragged over: {got:?}");
    // The editor.
    let file = h.dir.join("copy.txt");
    std::fs::write(&file, "alpha beta gamma\n").unwrap();
    h.app.open_file("local", &file.display().to_string().replace('\\', "/"), 1);
    assert!(h.wait_for(20.0, |h| h.shows("alpha beta gamma")), "opened");
    let idx = h.app.win.editor.tabs.len() - 1;
    let edit_id = h.app.editor_id(idx);
    let range = |h: &Harness| TextEdit::load_state(&h.ctx, edit_id).and_then(|s| s.cursor.char_range()).map(|r| (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index)));
    let line = h.find("alpha beta gamma").unwrap();
    let cw = line.width() / 16.0;
    // (The block is the line and the empty one after it.)
    let at = |k: f32| egui::pos2(line.min.x + k * cw, line.min.y + line.height() * 0.25);
    h.drag(at(6.0), at(10.0));
    assert_eq!(range(&h), Some((6, 10)), "\"beta\" dragged over");
    h.copied = None;
    h.right_click(at(8.5));
    assert_eq!(range(&h), Some((6, 10)), "kept by a right click in it");
    h.click_text("Copy");
    h.frames(2);
    assert_eq!(h.copied.as_deref(), Some("beta"));
    h.right_click(at(1.5));
    h.key(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(range(&h).is_some_and(|(a, b)| a == b && a <= 2), "a right click outside it: the cursor there ({:?})", range(&h));
}

/// A hover with much to say (a library's documentation): shown as big as
/// it may be from the first (120 columns by 36 lines of the editor's font,
/// within the window; it was 80 by 20, small on a big screen), not a box
/// to be made bigger by hand.
#[test]
fn a_long_hover_is_shown_big_enough() {
    let dir = std::env::temp_dir().join(format!("weft-lsp-long-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pyproject.toml"), "").unwrap();
    let fake = dir.join("fake.py");
    std::fs::write(&fake, weft_core::lsp::FAKE_SERVER).unwrap();
    let file = dir.join("m.py");
    std::fs::write(&file, "x = long\n").unwrap();
    let py = weft_core::lsp::find_program(crate::testkit::py()).unwrap().display().to_string();
    let mut h = Harness::new(json!({"lsp": {"langs": {"python": {"command": py, "args": [fake.display().to_string()]}}}}));
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(60.0, |h| h.shows("fake-lsp 1.0")), "the server up");
    let word = h.find("x = long").unwrap();
    // (The block is the line and the empty one after it.)
    let on = egui::pos2(word.min.x + word.width() * 6.5 / 8.0, word.min.y + word.height() * 0.25);
    h.hover(on);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive())), "hover shown");
    h.frames(3);
    let rect = h.app.win.lsp.shown.as_ref().unwrap().rect;
    let mono = egui::FontId::monospace(h.app.model.settings.font_size - 1.0);
    let cell = h.app.model.ctx.fonts(|f| egui::vec2(f.glyph_width(&mono, 'x'), f.row_height(&mono)));
    // (A screen of a big monitor's size: room for all of it.)
    let screen = h.app.model.ctx.screen_rect();
    let want = (egui::vec2(120.0, 36.0) * cell).min(screen.size() * 0.9);
    assert!(rect.width() >= want.x * 0.95 && rect.height() >= want.y * 0.95, "as big as it may be: {:?} for {want:?}", rect.size());
    // Some of it dragged over, a right click on it: Copy copies that.
    let t = h.find("This function does").unwrap();
    let y = t.min.y + cell.y * 0.5;
    h.drag(egui::pos2(t.min.x + 1.0, y), egui::pos2(t.min.x + 80.0, y));
    h.copied = None;
    h.right_click(egui::pos2(t.min.x + 30.0, y));
    assert!(h.shows("Copy all"), "its menu");
    // (The menu's, not the toolbar's.)
    let copy = h.texts.iter().find(|(s, r)| s == "Copy" && r.min.y > t.min.y).map(|(_, r)| r.center()).expect("Copy in the menu");
    h.click(copy);
    h.frames(2);
    let got = h.copied.clone().unwrap_or_default();
    assert!(got.starts_with("This fu") && got.len() < 20, "what was dragged over: {got:?}");
    assert!(h.app.win.lsp.shown.is_some(), "still shown");
}

/// The editor with a language server (a stand-in in Python, given as the
/// Python language's program in the settings), on `host`: started as a
/// file is opened, in its project's folder, its settings given; what it
/// finds wrong comes as the text changes; the definition of a word, its
/// references in Search with their lines, what it says of a word under
/// the pointer; the toolbar names it.
fn editor_with_a_language_server(host: &str, profiles: serde_json::Value) {
    use egui::TextEdit;
    let dir = std::env::temp_dir().join(format!("weft-lsp-{host}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("proj").join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(dir.join("proj").join("pyproject.toml"), "").unwrap();
    let fake = dir.join("fake.py");
    std::fs::write(&fake, weft_core::lsp::FAKE_SERVER).unwrap();
    let file = src.join("m.py");
    std::fs::write(&file, "word bad\nmore word\n").unwrap();
    let py = weft_core::lsp::find_program(crate::testkit::py()).unwrap().display().to_string();
    let mut h = Harness::new(json!({
        "profiles": profiles,
        "remote_python": [crate::testkit::py()],
        "lsp": {"langs": {"python": {"command": py, "args": [fake.display().to_string()], "settings": {"fake": {"n": 1}}}}},
    }));
    if host != "local" {
        h.app.ensure_conn(host);
        assert!(h.wait_for(120.0, |h| h.app.model.conns.get(host).is_some_and(|c| c.status == crate::host::ConnStatus::Ready)), "the agent is up");
    }
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file(host, &path, 1);
    let diags = |h: &Harness| h.app.model.lsp.diags.get(&(host.to_string(), path.clone())).map(|d| d.iter().map(|d| d.pieces.clone()).collect::<Vec<_>>());
    assert!(h.wait_for(60.0, |h| diags(h) == Some(vec![vec![(5, 8)]])), "what is wrong: \"bad\" ({:?}; {:?})", diags(&h), h.app.model.lsp.servers.iter().map(|s| (&s.state, &s.log)).collect::<Vec<_>>());
    let said = |h: &Harness| h.app.model.lsp.servers[0].log.iter().any(|l| l.contains(r#"settings: [{"n": 1}]"#));
    assert!(h.wait_for(20.0, said), "its settings given: {:?}", h.app.model.lsp.servers[0].log);
    let s = &h.app.model.lsp.servers[0];
    assert_eq!(s.root.replace('\\', "/").to_lowercase(), dir.join("proj").display().to_string().replace('\\', "/").to_lowercase(), "its project's folder");
    assert!(h.wait_for(5.0, |h| h.shows("fake-lsp 1.0") && h.shows("\u{2716} 1")), "the toolbar names it and its problems");
    // Typed: what is wrong as it is now.
    let idx = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
    h.app.model.docs[h.app.win.editor.tabs[idx].doc].text = "word bad bad\nmore word\n".into();
    assert!(h.wait_for(30.0, |h| diags(h).is_some_and(|d| d.len() == 2)), "changes are sent");
    // A word's definition: the cursor goes to it.
    let edit_id = h.app.editor_id(idx);
    let cursor = |h: &Harness| TextEdit::load_state(&h.ctx, edit_id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index);
    let put = |h: &mut Harness, at: usize| {
        let mut st = TextEdit::load_state(&h.ctx, edit_id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
        st.store(&h.ctx, edit_id);
    };
    // "word" of "more word": line 1, character 13 + 5. F12 (a command
    // of COMMANDS, the keyboard in the editor).
    h.ctx.memory_mut(|m| m.request_focus(edit_id));
    put(&mut h, 18);
    h.frames(2);
    assert_eq!(cursor(&h), Some(18));
    h.key(Key::F12, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| cursor(h) == Some(0)), "F12: to its definition: {:?}", cursor(&h));
    // Go back (Ctrl+Alt+-): where it was asked from; Go forward
    // (Ctrl+Shift+-): to the definition again; nothing more back: said.
    h.key(Key::Minus, Modifiers::CTRL | Modifiers::ALT);
    assert!(h.wait_for(5.0, |h| cursor(h) == Some(18)), "back: {:?}", cursor(&h));
    h.key(Key::Minus, Modifiers::CTRL | Modifiers::SHIFT);
    assert!(h.wait_for(5.0, |h| cursor(h) == Some(0)), "forward: {:?}", cursor(&h));
    assert_eq!((h.app.win.lsp.back.len(), h.app.win.lsp.forward.len()), (1, 0));
    // A right click on the text: the server's actions; Go to definition
    // from there, on the word clicked (the cursor put on it).
    h.frames(2);
    // The text drawn as one block of 3 rows ("word bad bad", "more word",
    // ""), monospace: the middle of character k of row r.
    let block = h.find("more word").unwrap();
    let char_at = |r: f32, k: f32| egui::pos2(block.min.x + (k + 0.5) * block.width() / 12.0, block.min.y + (r + 0.5) * block.height() / 3.0);
    // On the "o" of "more word"'s "word" (13 + 6).
    let on_word = char_at(1.0, 6.0);
    h.right_click(on_word);
    assert!(h.shows("Find references") && h.shows("Go back") && h.shows("Paste") && h.shows("Select all"), "the menu: editing, then the server's");
    assert_eq!(cursor(&h), Some(19), "the cursor put on the word clicked");
    h.click_text("Go to definition");
    assert!(h.wait_for(20.0, |h| cursor(h) == Some(0)), "from the menu: {:?}", cursor(&h));
    assert_eq!(h.app.win.lsp.back.last().map(|s| (s.line, s.col)), Some((1, 6)), "back to where it was clicked");
    // The pointer resting on a word: what the server says, in a box that
    // stays where it came while the pointer goes over it (to read, scroll,
    // copy), and goes a moment after the pointer is on neither; Esc too.
    h.hover(on_word);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive())), "hover shown");
    // (Its first frame only measures it: where it is, from the next.)
    h.frames(3);
    let rect = h.app.win.lsp.shown.as_ref().unwrap().rect;
    h.hover(rect.center());
    std::thread::sleep(std::time::Duration::from_millis(600));
    h.frames(3);
    assert!(h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.min == rect.min), "kept, where it was, with the pointer over it");
    h.hover(rect.right_bottom() + egui::vec2(200.0, 200.0));
    std::thread::sleep(std::time::Duration::from_millis(600));
    h.frames(3);
    assert!(h.app.win.lsp.shown.is_none(), "gone once the pointer is elsewhere");
    h.hover(on_word);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.is_some()), "shown again");
    h.key(Key::Escape, Modifiers::NONE);
    std::thread::sleep(std::time::Duration::from_millis(700));
    h.frames(3);
    assert!(h.app.win.lsp.shown.is_none(), "Esc: gone, and not back on the same word");
    // Its corner dragged: bigger, by as much as the pointer went, and kept
    // (settings); a double click on it: back to the size that fits.
    let other = char_at(1.0, 1.0);
    h.hover(other);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive())), "hover on another word");
    h.frames(3);
    let rect = h.app.win.lsp.shown.as_ref().unwrap().rect;
    h.drag(rect.max - egui::vec2(3.0, 3.0), rect.max + egui::vec2(117.0, 77.0));
    h.frames(3);
    let grown = h.app.win.lsp.shown.as_ref().map(|s| s.rect);
    assert!(grown.is_some_and(|g| g.min == rect.min && (g.size() - rect.size() - egui::vec2(120.0, 80.0)).length() < 4.0), "bigger by the drag: {rect:?} -> {grown:?}");
    assert!(h.app.model.settings.hover_size.is_some(), "its size kept");
    let saved = std::fs::read_to_string(h.dir.join("settings.json")).unwrap_or_default();
    assert!(saved.contains("hover_size"), "saved: {saved}");
    let grown = grown.unwrap();
    h.double_click(grown.max - egui::vec2(3.0, 3.0));
    // (Back on it, smaller now: off it, it goes after half a second, which
    // a busy PC can take for these frames: then shown again.)
    h.hover(rect.center());
    h.frames(3);
    if h.app.win.lsp.shown.is_none() {
        h.hover(other);
        assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive())), "shown again after the double click");
        h.frames(3);
    }
    assert!(h.app.model.settings.hover_size.is_none(), "a double click on the corner: the size that fits again");
    assert!(h.app.win.lsp.shown.as_ref().is_some_and(|s| (s.rect.size() - rect.size()).length() < 1.0), "as it was: {rect:?} -> {:?}", h.app.win.lsp.shown.as_ref().map(|s| s.rect));
    // One side alone: that one follows, the other stays.
    let r0 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    h.drag(egui::pos2(r0.right() - 2.0, r0.top() + 4.0), egui::pos2(r0.right() + 58.0, r0.top() + 4.0));
    h.frames(3);
    let r1 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    assert!((r1.width() - r0.width() - 60.0).abs() < 2.0 && (r1.height() - r0.height()).abs() < 1.0, "the right edge: wider only: {r0:?} -> {r1:?}");
    h.drag(egui::pos2(r1.left() + 4.0, r1.bottom() - 2.0), egui::pos2(r1.left() + 4.0, r1.bottom() + 38.0));
    h.frames(3);
    let r2 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    assert!((r2.height() - r1.height() - 40.0).abs() < 2.0 && (r2.width() - r1.width()).abs() < 1.0, "the bottom edge: taller only: {r1:?} -> {r2:?}");
    // (The side not dragged keeps its kept lines, whatever room is left:
    // more than the screen has here.)
    if let Some(s) = h.app.model.settings.hover_size.as_mut() {
        s[1] = 100.0;
    }
    h.frames(2);
    let lines = h.app.model.settings.hover_size.map(|s| s[1]);
    h.drag(egui::pos2(r2.right() - 2.0, r2.top() + 4.0), egui::pos2(r2.right() + 8.0, r2.top() + 4.0));
    h.frames(3);
    assert_eq!(h.app.model.settings.hover_size.map(|s| s[1]), lines, "the right edge leaves the lines");
    let r2 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    // Kept in columns: the font made bigger, so is it (its width as sized).
    let font = h.app.model.settings.font_size;
    h.app.model.settings.font_size = font + 6.0;
    h.frames(4);
    let wide = h.app.win.lsp.shown.as_ref().unwrap().rect;
    let (cols, cw) = (h.app.model.settings.hover_size.unwrap()[0], h.ctx.fonts(|f| f.glyph_width(&egui::FontId::monospace(font + 5.0), 'x')));
    assert!((wide.width() - (cols * cw + 14.0)).abs() < 2.0 && wide.width() > r2.width() + 20.0, "{cols} columns of the bigger font: {r2:?} -> {wide:?}");
    h.app.model.settings.font_size = font;
    h.frames(4);
    let r2 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    // Past the screen: its edges stop at the screen's, where it was.
    h.drag(r2.max - egui::vec2(3.0, 3.0), egui::pos2(1700.0, 1300.0));
    h.frames(3);
    let r3 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    assert!(r3.min == r2.min && r3.max.x <= 1200.5 && r3.max.y <= 800.5 && r3.max.x > 1190.0 && r3.max.y > 790.0, "to the screen's edge, not moved: {r2:?} -> {r3:?}");
    // Esc while its edge is held: it goes, and the size is taken once let go.
    let r3 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    let grip = r3.max - egui::vec2(3.0, 3.0);
    h.frame(vec![egui::Event::PointerMoved(grip)]);
    h.frame(vec![h.button(grip, egui::PointerButton::Primary, true)]);
    for k in 1..=3 {
        h.frame(vec![egui::Event::PointerMoved(grip - egui::vec2(20.0, 20.0) * k as f32)]);
    }
    assert!(h.app.win.lsp.sizing.is_some(), "being sized");
    h.key(Key::Escape, Modifiers::NONE);
    let up = grip - egui::vec2(60.0, 60.0);
    h.frame(vec![h.button(up, egui::PointerButton::Primary, false)]);
    h.frames(2);
    assert!(h.app.win.lsp.shown.is_none() && h.app.win.lsp.sizing.is_none(), "gone, and no longer sized");
    // Shown again (another word): a menu opened over it is on top of it
    // (the toolbar's), and a right click's menu sends it away.
    h.hover(on_word);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive())), "hover on a word again");
    h.frames(3);
    h.click(h.at("fake-lsp 1.0"));
    let hover_layer = egui::LayerId::new(egui::Order::Foreground, h.app.win.id("lsp-hover"));
    let top = h.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Foreground));
    let drawn = h.ctx.memory(|m| m.areas().visible_last_frame(&hover_layer));
    assert!(h.app.win.lsp.shown.is_some() && drawn && h.shows("Find references") && top.is_some() && top != Some(hover_layer), "the toolbar's menu over the hover (drawn among them {drawn}): {top:?}");
    h.click(h.at("fake-lsp 1.0"));
    h.frames(2);
    assert!(!h.shows("Find references"), "the menu closed");
    h.hover(other);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.is_some()), "hover shown before the right click");
    // A right click with it shown: the menu, the hover out of its way.
    h.right_click(other);
    h.frames(2);
    assert!(h.shows("Find references") && h.app.win.lsp.shown.is_none(), "the menu, not under the hover");
    std::thread::sleep(std::time::Duration::from_millis(700));
    h.frames(3);
    assert!(h.app.win.lsp.shown.is_none(), "not back while the menu is open");
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    // Its top dragged: moved by as much as the pointer went, its size as
    // it was; it stays there with the pointer elsewhere, even on another
    // word (none of its own shown meanwhile), till Esc; moved again, a
    // click off it sends it away; and so does a file with no server.
    h.app.model.settings.hover_size = None;
    h.hover(on_word);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive())), "hover to move");
    h.frames(3);
    let r0 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    let by = egui::vec2(-150.0, 90.0);
    let top = egui::pos2(r0.center().x, r0.top() + 4.0);
    h.drag(top, top + by);
    h.frames(3);
    let r1 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    assert!((r1.min - r0.min - by).length() < 2.0 && (r1.size() - r0.size()).length() < 1.0, "moved by the drag, its size as it was: {r0:?} -> {r1:?}");
    assert!(!h.app.win.lsp.moving && h.app.win.lsp.sizing.is_none(), "let go");
    let away = egui::pos2((r1.right() + 60.0).min(1190.0), (r1.bottom() + 60.0).min(790.0));
    h.hover(away);
    std::thread::sleep(std::time::Duration::from_millis(700));
    h.frames(3);
    assert!(h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.min == r1.min), "moved: it stays with the pointer elsewhere");
    h.hover(other);
    std::thread::sleep(std::time::Duration::from_millis(900));
    h.frames(3);
    assert!(h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.min == r1.min && s.moved), "on another word: still the one moved, none of the other's");
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.win.lsp.shown.is_none(), "Esc: gone");
    // (A press on its top held still: not moved.)
    h.hover(on_word);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive())), "hover to hold");
    h.frames(3);
    let r0 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    let top = egui::pos2(r0.center().x, r0.top() + 4.0);
    h.frame(vec![egui::Event::PointerMoved(top)]);
    h.frame(vec![h.button(top, egui::PointerButton::Primary, true)]);
    // (A second of frames: past a click's time, a drag to egui.)
    for _ in 0..60 {
        h.frame(vec![]);
    }
    h.frame(vec![h.button(top, egui::PointerButton::Primary, false)]);
    h.frames(2);
    assert!(h.app.win.lsp.shown.as_ref().is_some_and(|s| !s.moved && s.rect.min == r0.min), "held still: not moved");
    h.hover(other);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive() && s.rect.min != r0.min)), "hover to move again");
    h.frames(3);
    let r0 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    let top = egui::pos2(r0.center().x, r0.top() + 4.0);
    h.drag(top, top + by);
    h.frames(3);
    assert!(h.app.win.lsp.shown.as_ref().is_some_and(|s| s.moved), "moved again");
    h.click(away);
    h.frames(3);
    assert!(h.app.win.lsp.shown.is_none(), "a click off it: gone");
    // Moved, then another file with a server in its editor: gone.
    h.hover(on_word);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive())), "hover before another .py");
    h.frames(3);
    let r0 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    let top = egui::pos2(r0.center().x, r0.top() + 4.0);
    h.drag(top, top + by);
    h.frames(3);
    assert!(h.app.win.lsp.shown.as_ref().is_some_and(|s| s.moved), "moved before another .py");
    let other_py = src.join("n.py");
    std::fs::write(&other_py, "more\n").unwrap();
    h.app.open_file(host, &other_py.display().to_string().replace('\\', "/"), 1);
    h.frames(3);
    // (Once it is read and shown.)
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.is_none()), "another file with a server: gone");
    h.app.open_file(host, &path, 1);
    h.frames(3);
    // Moved, then the editor on a file with no server and back: not there.
    h.hover(on_word);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.shown.as_ref().is_some_and(|s| s.rect.is_positive())), "hover before another file");
    h.frames(3);
    let r0 = h.app.win.lsp.shown.as_ref().unwrap().rect;
    let top = egui::pos2(r0.center().x, r0.top() + 4.0);
    h.drag(top, top + by);
    h.frames(3);
    assert!(h.app.win.lsp.shown.as_ref().is_some_and(|s| s.moved), "moved before another file");
    let notes = dir.join("notes.txt");
    std::fs::write(&notes, "plain\n").unwrap();
    h.app.open_file(host, &notes.display().to_string().replace('\\', "/"), 1);
    assert!(h.wait_for(20.0, |h| h.shows("plain")), "the text file shown");
    h.frames(3);
    h.app.open_file(host, &path, 1);
    h.frames(3);
    assert!(h.app.win.lsp.shown.is_none(), "back on its file: not there");
    // (The others closed: what follows is of this file alone.)
    h.app.win.editor.tabs.retain(|t| h.app.model.docs[t.doc].path == path);
    h.app.win.editor.active = idx;
    h.frames(3);
    put(&mut h, 0);
    h.frames(2);
    // F8 / Shift+F8: from problem to problem ("bad" at 5 and 9), round
    // from the last to the first.
    for (shift, at) in [(false, 5), (false, 9), (false, 5), (true, 9)] {
        h.key(Key::F8, if shift { Modifiers::SHIFT } else { Modifiers::NONE });
        assert!(h.wait_for(5.0, |h| cursor(h) == Some(at)), "F8 (shift {shift}): to {at}: {:?}", cursor(&h));
    }
    // Its references (Shift+F12), in Search, with their lines and the word
    // marked.
    put(&mut h, 18);
    h.frames(2);
    h.key(Key::F12, Modifiers::SHIFT);
    assert!(h.wait_for(20.0, |h| h.app.win.side.grep.as_ref().is_some_and(|g| g["note"].as_str().is_some_and(|n| n.starts_with("2 references to word")))), "references listed");
    let g = h.app.win.side.grep.clone().unwrap();
    let rest = |i: usize| g["hits"][i].as_array().map(|a| a[1..].to_vec());
    assert_eq!(rest(0), json!([1, "word bad bad", [[0, 4]]]).as_array().cloned());
    assert_eq!(rest(1), json!([2, "more word", [[5, 9]]]).as_array().cloned());
    assert!(h.app.win.side.tab == crate::app::SideTab::Search && h.app.win.state.sidebar);
    // What it says of a word.
    h.app.lsp_hover(idx, 18);
    assert!(h.wait_for(20.0, |h| h.app.win.lsp.hover.as_ref().is_some_and(|x| x.text == "word `word`")), "hover");
    // The Outline (the palette's command): the file's symbols as a tree,
    // as it is now; clicked, the cursor on a symbol's name (Go back comes
    // back); the symbol the cursor is in marked; folded by its arrow; the
    // filter; an edit's symbols once the server has it.
    let text = "class Box:\n    def open(self):\n        pass\n\ndef bad_word():\n    pass\n";
    h.app.model.docs[h.app.win.editor.tabs[idx].doc].text = text.into();
    put(&mut h, 0);
    h.command("outline");
    let tree = |h: &Harness| h.app.win.lsp.outline_tree().unwrap_or_default();
    assert!(h.wait_for(20.0, |h| tree(h) == "Box(open) bad_word"), "the symbols: {:?}", tree(&h));
    assert!(h.app.win.side.tab == crate::app::SideTab::Outline && h.app.win.state.sidebar, "the Outline shown");
    h.frames(2);
    let filter_id = h.app.win.side_id("outline-filter");
    assert!(h.ctx.memory(|m| m.has_focus(filter_id)), "the palette's Outline: the keys in its filter");
    let followed = h.app.win.lsp.outline.followed.clone();
    assert!(followed.is_some(), "the cursor's row followed");
    assert!(h.has("Box") && h.has("open") && h.has("bad_word") && h.has("method") && h.has("class"), "drawn with what each is");
    assert_eq!(h.app.win.lsp.outline.here, ["Box"], "the cursor in Box");
    h.click(h.at_exact("bad_word"));
    h.frames(2);
    let to = text.find("bad_word").unwrap();
    assert!(h.wait_for(5.0, |h| cursor(h) == Some(to)), "to its name: {:?}", cursor(&h));
    assert!(h.ctx.memory(|m| m.has_focus(edit_id)), "the keyboard to the editor");
    h.frames(2);
    assert_eq!(h.app.win.lsp.outline.here, ["bad_word"], "the mark follows the cursor");
    assert!(h.app.win.lsp.outline.followed != followed, "the marked row followed as it moved");
    h.key(Key::Minus, Modifiers::CTRL | Modifiers::ALT);
    assert!(h.wait_for(5.0, |h| cursor(h) == Some(0)), "Go back: where it was: {:?}", cursor(&h));
    put(&mut h, text.find("pass").unwrap());
    h.frames(2);
    assert_eq!(h.app.win.lsp.outline.here, ["Box", "open"], "within a method: the method");
    // Folded by its arrow (left of the name): its methods hidden, Box marked.
    let b = h.find("Box").unwrap();
    h.click(egui::pos2(b.left() - 8.0, b.center().y));
    h.frames(2);
    assert!(!h.has("open") && h.has("Box"), "folded");
    h.click(egui::pos2(b.left() - 8.0, b.center().y));
    h.frames(2);
    assert!(h.has("open"), "unfolded");
    // The filter: what is found and what holds it.
    h.click(h.at("filter: a symbol"));
    h.type_text("ope");
    h.frames(2);
    assert!(h.has("open") && h.has("Box") && !h.has("bad_word"), "filtered");
    // The keys in it: Down chooses the next row, Enter goes to it; Esc
    // clears what is typed.
    h.key(Key::ArrowDown, Modifiers::NONE);
    h.key(Key::Enter, Modifiers::NONE);
    let to = text.find("open").unwrap();
    assert!(h.wait_for(5.0, |h| cursor(h) == Some(to)), "Enter: to the chosen one: {:?}", cursor(&h));
    h.click(h.at_exact("ope"));
    h.key(Key::Escape, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.win.lsp.outline.filter.is_empty() && h.has("bad_word"), "Esc: the filter cleared");
    // Edited: the symbols as they are then.
    h.app.model.docs[h.app.win.editor.tabs[idx].doc].text = format!("{text}def more():\n    pass\n");
    assert!(h.wait_for(20.0, |h| tree(h) == "Box(open) bad_word more"), "after an edit: {:?}", tree(&h));
    // Its server started again: asked again of the new one (not what the
    // old one said kept).
    let old = h.app.win.lsp.outline_by().unwrap();
    h.app.lsp_restart(old);
    assert!(h.wait_for(30.0, |h| h.app.win.lsp.outline_by().is_some_and(|s| s != old) && tree(h) == "Box(open) bad_word more"), "after a restart: {:?}", (h.app.win.lsp.outline_by(), tree(&h)));
    // Closed: the server is told. Settings changed but not its: it goes
    // on; its own changed: it is ended.
    h.app.win.editor.tabs.remove(idx);
    h.frames(3);
    assert!(h.shows("No file in the editor"), "the Outline says why it is empty");
    assert!(h.app.model.lsp.diags.is_empty());
    h.app.model.settings.lsp.langs.insert("go".into(), Default::default());
    h.app.model.settings.lsp.langs.get_mut("go").unwrap().command = "gopls-elsewhere".into();
    h.app.lsp_settings_changed();
    assert_eq!(h.app.model.lsp.servers.len(), 1, "another language's settings: it goes on");
    h.app.model.settings.lsp.langs.get_mut("python").unwrap().settings = json!({"fake": {"n": 2}});
    h.app.lsp_settings_changed();
    assert!(h.app.model.lsp.servers.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A server that ends unasked is started again with its file; ended 5
/// times in 3 minutes, it stays ended and says so; Restart starts it anew.
#[test]
fn a_server_that_ends_is_started_again_five_times_at_most() {
    let dir = std::env::temp_dir().join(format!("weft-lsp-crash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("fake.py");
    std::fs::write(&fake, weft_core::lsp::FAKE_SERVER).unwrap();
    let file = dir.join("m.py");
    std::fs::write(&file, "x = 1\n").unwrap();
    let py = weft_core::lsp::find_program(crate::testkit::py()).unwrap().display().to_string();
    let mut h = Harness::new(json!({
        "profiles": [{"name": "local", "kind": "local"}, crate::testkit::idle_profile("t")],
        "lsp": {"langs": {"python": {"command": py, "args": [fake.display().to_string(), "--crash-on-open"]}}},
    }));
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    let status = |h: &Harness| h.app.lsp_status(0).map(|s| (s.ended, s.words));
    let crashes = |h: &Harness| h.app.model.lsp.crashes.values().map(Vec::len).sum::<usize>();
    assert!(h.wait_for(60.0, |h| status(h).is_some_and(|(ended, w)| ended && w.contains("ended 5 times in 3 minutes"))), "said: {:?}", status(&h));
    assert_eq!((crashes(&h), h.app.model.lsp.servers.len()), (5, 1), "4 started again, the 5th kept to say why");
    h.frames(5);
    assert_eq!(crashes(&h), 5, "not started again on its own");
    let sid = h.app.lsp_status(0).and_then(|s| s.sid).unwrap();
    h.app.lsp_restart(sid);
    assert_eq!(crashes(&h), 0, "Restart: counted anew");
    assert!(h.wait_for(30.0, |h| crashes(h) >= 1), "started again: {:?}", status(&h));
    drop(h);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_editor_asks_a_language_server_on_this_pc() {
    editor_with_a_language_server("local", json!([{"name": "local", "kind": "local"}, crate::testkit::idle_profile("t")]));
}

/// The same with the server on a "remote" host: run by weft's agent there
/// (a shell here plays the host), its messages through the agent's link.
#[test]
fn the_editor_asks_a_language_server_through_the_agent() {
    let sh = if cfg!(windows) { "C:/Program Files/Git/bin/bash.exe" } else { "sh" };
    if cfg!(windows) && !std::path::Path::new(sh).is_file() {
        return;
    }
    let remote = json!({"name": "r", "kind": "custom", "pty": [crate::testkit::py(), "-c", "import time; time.sleep(120)"], "agent": [sh, "-c"]});
    editor_with_a_language_server("r", json!([crate::testkit::idle_profile("t"), remote]));
}

/// A language with no server found: said in the toolbar with how to get
/// one, and nothing started; turned off for it: nothing looked for.
#[test]
fn a_language_without_a_server_says_how_to_get_one() {
    let dir = std::env::temp_dir().join(format!("weft-lsp-none-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("x.zig");
    std::fs::write(&file, "const x = 1;\n").unwrap();
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}, crate::testkit::idle_profile("t")], "lsp": {"langs": {"zig": {"command": "weft-no-such-zls"}}}}));
    let path = file.display().to_string().replace('\\', "/");
    h.app.open_file("local", &path, 1);
    assert!(h.wait_for(20.0, |h| h.app.lsp_status(0).is_some_and(|s| s.ended && s.words.contains("not found: weft-no-such-zls") && s.words.contains("zls from its releases"))), "said: {:?}", h.app.lsp_status(0).map(|s| s.words));
    h.frames(2);
    assert!(h.shows("zls: not found: weft-no-such-zls"), "in the toolbar, why");
    h.app.model.settings.lsp.langs.get_mut("zig").unwrap().enabled = Some(false);
    let before = h.app.model.settings.clone();
    h.app.settings_changed(&before);
    h.app.lsp_settings_changed();
    h.frames(3);
    assert!(h.app.model.lsp.servers.is_empty());
    assert!(h.app.lsp_status(0).is_some_and(|s| s.words.contains("off for Zig")), "{:?}", h.app.lsp_status(0).map(|s| s.words));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Search tab searches as typed, as VS Code's: no Enter, a moment after
/// the last key (one search, not one a key); ignore case or the mode
/// changed searches again; a bad regex is said under the field (it was a
/// toast); a glob is found anywhere in a line, the part marked; emptied,
/// the results go.
/// Two side panels on one tab, each its own folder: a key typed in one goes
/// in once (their fields were one id: both took it), and the one typed in
/// searches as typed, in its own folder (each one's folder put off the
/// other's: nothing was searched).
#[test]
fn two_side_panels_on_one_tab() {
    use crate::app::{Dock, PanelId, Region, SideTab};
    use crate::editfind::MatchMode;
    let (mut h, dir) = tree_harness();
    side_tab(&mut h, "Search");
    h.app.win.side.grep_mode = MatchMode::Text;
    h.app.split_panel(PanelId::first(Region::Side), Dock::Bottom);
    h.app.win.state.side_tabs.insert(1, SideTab::Search);
    h.app.win.side_views.get_mut(&1).unwrap().root = Some(("local".into(), format!("{dir}/src")));
    h.frames(2);
    // The field of the lower panel (its hint, in its rect).
    let field_in = |h: &Harness, hint: &str| {
        let lower = h.app.win.panel_rects[&PanelId { region: Region::Side, n: 1 }];
        h.texts.iter().filter(|(t, _)| t == hint).map(|(_, r)| r.center()).find(|p| lower.contains(*p)).unwrap_or_else(|| panic!("{hint} in the lower panel"))
    };
    let field = field_in(&h, MatchMode::Text.line_hint());
    h.click(field);
    h.type_text("needle");
    assert_eq!(h.app.win.side.grep_q, "needle", "typed once");
    assert!(
        h.wait_for(20.0, |h| !h.app.win.side.grep_busy && h.app.win.side.grep.is_some() && h.app.win.side.grep_key.as_ref().is_some_and(|k| k.1.ends_with("/src") && k.3 == "needle")),
        "searched as typed, in its own folder: {:?}",
        h.app.win.side.grep_key
    );
    // History in both: one key, one letter.
    h.app.win.state.side_tabs.insert(0, SideTab::History);
    h.app.win.state.side_tabs.insert(1, SideTab::History);
    h.app.win.side.tab = SideTab::History;
    h.frames(3);
    let field = field_in(&h, "search commands\u{2026}");
    h.click(field);
    h.type_text("ab");
    assert_eq!(h.app.win.records_query, "ab", "typed once");
}

/// A side panel or an editor closes from its own header, not only from
/// the terminal's toolbar: one of two goes by its x, the other stays; the
/// last is hidden by its x (or the grip's menu), the editor's files kept,
/// its key bringing it back where it was.
#[test]
fn a_panel_closes_from_its_header() {
    use crate::app::{Dock, PanelId, Region};
    let (mut h, dir) = tree_harness();
    h.app.split_panel(PanelId::first(Region::Side), Dock::Bottom);
    h.frames(2);
    h.click_icon("close this side panel (the others stay)");
    h.frames(2);
    assert_eq!(h.app.panels_of(Region::Side).len(), 1, "one of two closed");
    assert!(h.app.win.state.sidebar, "the other stays");
    let side = |h: &Harness| h.app.win.panel_rects.iter().find(|(p, _)| p.region == Region::Side).map(|(_, r)| *r);
    let was = side(&h);
    h.click_icon("close the side panel (");
    h.frames(2);
    assert!(!h.app.win.state.sidebar, "the last hidden");
    h.command("side_panel");
    assert!(h.wait_for(10.0, |h| h.app.win.state.sidebar && side(h).is_some()), "its key brings it back");
    assert_eq!(side(&h), was, "where it was");
    // The grip's menu: the same.
    let grip = h.app.win.panel_rects.iter().find(|(p, _)| p.region == Region::Side).map(|(_, r)| egui::pos2(r.left() + 10.0, r.top() + 16.0)).unwrap();
    h.right_click(grip);
    h.frames(2);
    h.click(h.at_exact("Close the side panel"));
    assert!(h.wait_for(5.0, |h| !h.app.win.state.sidebar), "hidden by the grip's menu");
    h.app.open_file("local", &format!("{dir}/readme.md"), 1);
    assert!(h.wait_for(10.0, |h| h.app.win.editor.visible && h.shows("read me")), "the editor shown");
    h.click_icon("close the editor");
    assert!(h.wait_for(5.0, |h| !h.app.win.editor.visible), "the editor hidden");
    assert_eq!(h.app.win.editor.tabs.len(), 1, "its file kept open");
    h.command("editor");
    assert!(h.wait_for(10.0, |h| h.app.win.editor.visible && h.shows("read me")), "its key brings it back, with its file");
}

/// A side panel or editor minimizes by its `–` into the status bar, one of
/// several or the last (docs/architecture.md 1.1, rule 3): the others take
/// its room; one minimized is a button with its name, two a list; a click
/// brings it back where it was. Its kind's toggle, or a file opened, bring
/// back an editor all minimized; minimized is kept with the window.
#[test]
fn a_panel_minimizes_into_the_status_bar() {
    use crate::app::{Dock, PanelId, Region};
    let (mut h, dir) = tree_harness();
    h.app.open_file("local", &format!("{dir}/readme.md"), 1);
    assert!(h.wait_for(10.0, |h| h.app.win.editor.visible && h.shows("read me")), "the editor shown");
    let rect = |h: &Harness, p: PanelId| h.app.win.panel_rects.get(&p).copied();
    let side = PanelId::first(Region::Side);
    let editor = PanelId::first(Region::Editor);
    let (side_was, terms_was) = (rect(&h, side).unwrap(), rect(&h, PanelId::TERMS).unwrap());
    // The side panel, the only one: its – minimizes it.
    let minus = h.icons.iter().filter(|(t, _)| t.starts_with("minimize this")).map(|(_, r)| *r).find(|r| side_was.contains(r.center())).unwrap();
    h.click(minus.center());
    h.frames(2);
    assert!(rect(&h, side).is_none() && h.app.win.state.minimized == [side], "out of the layout");
    assert!(rect(&h, PanelId::TERMS).unwrap().width() > terms_was.width(), "the terminal took its room");
    assert!(h.app.win.state.sidebar, "minimized, not hidden");
    let saved = serde_json::to_value(&h.app.win.state).unwrap();
    assert_eq!(saved["minimized"][0]["region"], "Side", "kept with the window: {}", saved["minimized"]);
    // One minimized: a button with its name.
    let button = h.at("Side panel \u{00b7} Files");
    // Two: the list of them.
    h.app.minimize_panel(editor);
    h.frames(2);
    assert!(rect(&h, editor).is_none() && !h.has("Side panel \u{00b7} Files"), "in the list now");
    h.click(h.at_exact("2 minimized \u{25b4}"));
    h.frames(2);
    assert!(h.has("Side panel \u{00b7} Files") && h.has("Editor \u{00b7} readme.md"), "both listed");
    h.click(h.at("Side panel \u{00b7} Files"));
    h.frames(2);
    assert_eq!(rect(&h, side), Some(side_was), "back where it was");
    let _ = button;
    // The editor, all of its kind minimized: its toggle brings it back.
    assert!(!h.app.region_shown(Region::Editor));
    h.command("editor");
    h.frames(2);
    assert!(rect(&h, editor).is_some() && h.app.win.state.minimized.is_empty(), "the toggle brought it back");
    // One of two editors minimized: a file opened goes to the other one.
    h.app.split_panel(editor, Dock::Bottom);
    h.frames(2);
    let second = h.app.panels_of(Region::Editor)[1];
    h.app.minimize_panel(editor);
    h.frames(2);
    assert_eq!(h.app.win.editor_focus, second.n, "commands go to the one on screen");
    h.app.open_file("local", &format!("{dir}/src/main.rs"), 1);
    assert!(h.wait_for(10.0, |h| h.shows("fn main")), "opened in the one on screen");
    assert_eq!(h.app.win.state.minimized, [editor], "the minimized one stays so");
    // All minimized: a file opened brings them back.
    h.app.minimize_panel(second);
    h.frames(2);
    h.app.open_file("local", &format!("{dir}/readme.md"), 1);
    h.frames(2);
    assert!(h.app.win.state.minimized.is_empty() && rect(&h, editor).is_some() && rect(&h, second).is_some(), "a file opened brought them back");
}

/// The terminal minimizes too, by the `–` of its tab bar or its toggle
/// (never the last panel on screen): out of the layout, the keyboard to a
/// panel on screen; the status bar says its active session, its list picks
/// another without bringing it back, its name brings it back. A new tab
/// or split brings it back; nothing else left on screen, it comes back.
#[test]
fn the_terminal_minimizes_into_the_status_bar() {
    use crate::app::{PanelId, Region};
    let (mut h, _dir) = tree_harness();
    h.app.new_tab("local", None);
    h.app.win.tabs[1].name = Some("second".into());
    h.app.win.tabs[0].name = Some("first".into());
    h.app.win.active_tab = 0;
    h.frames(2);
    let rect = |h: &Harness, p: PanelId| h.app.win.panel_rects.get(&p).copied();
    let side = PanelId::first(Region::Side);
    let side_was = rect(&h, side).unwrap();
    let minus = h.icons.iter().find(|(t, _)| t.starts_with("minimize the terminal into")).map(|(_, r)| *r).expect("the tab bar's –");
    h.click(minus.center());
    h.frames(2);
    assert!(rect(&h, PanelId::TERMS).is_none() && h.app.win.state.minimized == [PanelId::TERMS], "out of the layout");
    assert!(rect(&h, side).unwrap().width() > side_was.width(), "the side panel took its room");
    assert!(!h.app.win.focus_term && h.app.win.last_panel == side, "the keyboard went to the panel on screen");
    // The last panel on screen is not minimized.
    assert!(!h.app.can_minimize(side));
    h.app.minimize_panel(side);
    h.frames(1);
    assert_eq!(h.app.win.state.minimized, [PanelId::TERMS]);
    // Its session said, another picked without showing it.
    assert!(h.has("Terminal \u{00b7} first"), "the active session said");
    h.click(h.at_exact("\u{25b4}"));
    h.frames(2);
    h.click(h.at_exact("second"));
    h.frames(2);
    assert_eq!(h.app.win.active_tab, 1, "picked");
    assert!(rect(&h, PanelId::TERMS).is_none() && h.has("Terminal \u{00b7} second"), "still minimized, the new one said");
    // Its name brings it back.
    h.click(h.at("Terminal \u{00b7} second"));
    h.frames(2);
    let pane = h.app.win.tabs[1].active;
    assert!(rect(&h, PanelId::TERMS).is_some() && h.app.win.state.minimized.is_empty(), "back");
    assert_eq!(h.app.model.ctx.memory(|m| m.focused()), Some(egui::Id::new(("pane", pane))), "with the keyboard");
    // Its toggle; a new tab brings it back.
    h.command("terminal_panel");
    h.frames(2);
    assert!(rect(&h, PanelId::TERMS).is_none(), "the toggle minimized it");
    h.app.new_tab("local", None);
    h.frames(2);
    assert!(rect(&h, PanelId::TERMS).is_some(), "a new tab brought it back");
    // Nothing else left on screen: it comes back.
    h.command("terminal_panel");
    h.frames(1);
    h.command("side_panel");
    h.frames(2);
    assert!(rect(&h, PanelId::TERMS).is_some() && h.app.win.state.minimized.is_empty(), "never an empty window");
    assert!(!h.app.can_minimize(PanelId::TERMS), "alone on screen: not minimized");
    // A pane's command (from the palette), a path put at the prompt (Files'
    // Insert path): back, each.
    h.command("side_panel");
    h.frames(1);
    let back = |h: &mut Harness, what: &str, f: &dyn Fn(&mut Harness)| {
        h.command("terminal_panel");
        h.frames(1);
        assert!(rect(h, PanelId::TERMS).is_none(), "minimized before {what}");
        f(h);
        h.frames(2);
        assert!(rect(h, PanelId::TERMS).is_some(), "{what} brought it back");
    };
    back(&mut h, "find", &|h| h.command("find"));
    h.key(Key::Escape, Modifiers::NONE);
    // (Every command seen in the terminal does: folding its blocks too,
    // done out of sight before.)
    back(&mut h, "fold all", &|h| h.command("fold_all"));
    // One that is not the terminal's leaves it minimized.
    h.command("terminal_panel");
    h.frames(1);
    h.command("cursor_style");
    h.frames(2);
    assert!(rect(&h, PanelId::TERMS).is_none(), "a setting's command: left minimized");
    h.command("cursor_style");
    h.command("cursor_style");
    h.command("terminal_panel");
    h.frames(1);
    let pane = h.app.active_pane_id().unwrap();
    back(&mut h, "a path sent", &|h| h.app.win.actions.push(crate::app::Action::Send(pane, b"x".to_vec())));
    // Minimized, a dialog closed does not leave the keyboard "the terminal's".
    h.command("terminal_panel");
    h.app.win.focus_term = true;
    h.frames(1);
    assert!(!h.app.win.focus_term, "not the terminal's while it is minimized");
}

/// A panel's own tab is its own whoever's turn it is: one set for a panel
/// that is not the focused one, or for the focused one, stays set over the
/// frames; the focused panel closed, the one left keeps the tab it showed
/// (it took the closed one's).
#[test]
fn a_panels_tab_is_its_own() {
    use crate::app::{Dock, PanelId, Region, SideTab};
    let (mut h, _dir) = tree_harness();
    h.size.x = 2000.0;
    open_text(&mut h, "a.txt", "this is a\n");
    open_text(&mut h, "b.txt", "this is b\n");
    let first = PanelId::first(Region::Side);
    h.app.split_panel(first, Dock::Bottom);
    h.frames(2);
    let second = *h.app.panels_of(Region::Side).iter().find(|p| **p != first).unwrap();
    assert_eq!(h.app.win.side_focus, first.n);
    assert_eq!((h.app.side_tab_of(first.n), h.app.side_tab_of(second.n)), (Some(SideTab::Files), Some(SideTab::Search)));
    // Set from outside for the one that is not focused, and for the focused.
    h.app.set_side_tab(second.n, SideTab::History);
    h.app.set_side_tab(first.n, SideTab::Git);
    h.frames(3);
    assert_eq!((h.app.side_tab_of(first.n), h.app.side_tab_of(second.n)), (Some(SideTab::Git), Some(SideTab::History)), "each its own, over the frames");
    assert_eq!(h.app.win.side.tab, SideTab::Git, "the focused one's is what commands see");
    // The other one focused: its own tab is what commands see, at once.
    h.app.focus_panel(second);
    assert_eq!(h.app.win.side.tab, SideTab::History);
    h.frames(2);
    assert_eq!((h.app.side_tab_of(first.n), h.app.side_tab_of(second.n)), (Some(SideTab::Git), Some(SideTab::History)));
    // The focused one closed: the one left keeps its own tab.
    h.app.close_panel(second);
    h.frames(3);
    assert_eq!(h.app.panels_of(Region::Side), vec![first]);
    assert_eq!(h.app.win.side_focus, first.n);
    assert_eq!(h.app.side_tab_of(first.n), Some(SideTab::Git), "not the closed one's");
    // The editors: the same for the file each shows.
    let ed = PanelId::first(Region::Editor);
    h.app.split_panel(ed, Dock::Right);
    h.frames(2);
    let ed2 = *h.app.panels_of(Region::Editor).iter().find(|p| **p != ed).unwrap();
    let name = |h: &Harness, n: u32| h.app.editor_file_of(n).map(|(_, p)| p.rsplit('/').next().unwrap().to_string());
    assert_eq!((name(&h, ed.n).as_deref(), name(&h, ed2.n).as_deref()), (Some("b.txt"), Some("b.txt")), "a split shows the same file");
    let a = h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).find(|f| f.path.ends_with("a.txt")).map(|f| (f.host.clone(), f.path.clone())).unwrap();
    h.app.set_editor_file(ed2.n, a.clone());
    h.frames(3);
    assert_eq!((name(&h, ed.n).as_deref(), name(&h, ed2.n).as_deref()), (Some("b.txt"), Some("a.txt")), "set for the one not focused");
    h.app.focus_panel(ed2);
    h.frames(1);
    h.app.close_panel(ed2);
    h.frames(3);
    assert_eq!(name(&h, ed.n).as_deref(), Some("b.txt"), "the one left keeps its file");
    // weft started again: each panel as it was (the first one's tab went
    // back to Files, its file to the one the focused editor showed).
    h.app.split_panel(first, Dock::Bottom);
    h.app.split_panel(ed, Dock::Right);
    h.frames(2);
    let second = *h.app.panels_of(Region::Side).iter().find(|p| **p != first).unwrap();
    let ed2 = *h.app.panels_of(Region::Editor).iter().find(|p| **p != ed).unwrap();
    h.app.set_side_tab(first.n, SideTab::Git);
    h.app.set_side_tab(second.n, SideTab::History);
    h.app.set_editor_file(ed2.n, a);
    h.app.focus_panel(ed2);
    // (The first side panel in a folder of its own, not the terminal's.)
    let mut view = h.app.side_view_of(first.n).unwrap();
    let (host, dir) = view.root.clone().expect("a folder shown");
    let up = dir.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap();
    view.root = Some((host.clone(), up.clone()));
    view.follow = false;
    h.app.set_side_view_of(first.n, view);
    h.frames(2);
    h.app.save_settings();
    h.restart();
    h.frames(3);
    assert_eq!((h.app.side_tab_of(first.n), h.app.side_tab_of(second.n)), (Some(SideTab::Git), Some(SideTab::History)), "the side panels' tabs, started again");
    let view = h.app.side_view_of(first.n).unwrap();
    assert_eq!((view.root, view.follow), (Some((host, up)), false), "and the first one's folder");
    assert_eq!((name(&h, ed.n).as_deref(), name(&h, ed2.n).as_deref()), (Some("b.txt"), Some("a.txt")), "the editors' files, started again");
}

/// An editor's tab dragged off its strip and let go over a panel opens a
/// new editor there showing it (VS Code's editor groups); the editor it
/// came from goes on to another tab. A side panel's view dragged off its
/// strip opens a new side panel with it. A drag along a strip still moves
/// an editor tab, and never reorders the side panel's fixed views.
#[test]
fn a_tab_dragged_off_its_strip_opens_a_panel() {
    use crate::app::{PanelId, Region};
    let (mut h, _dir) = tree_harness();
    h.size.x = 2400.0;
    open_text(&mut h, "a.txt", "this is a\n");
    open_text(&mut h, "b.txt", "this is b\n");
    let rect = |h: &Harness, p: PanelId| h.app.win.panel_rects.get(&p).copied().unwrap();
    let editor = PanelId::first(Region::Editor);
    let shows = |h: &Harness, n: u32| h.app.win.editor_shows.get(&n).map(|(_, p)| p.rsplit('/').next().unwrap().to_string());
    assert_eq!(shows(&h, editor.n).as_deref(), Some("b.txt"));
    // b's tab, down into the terminal near its right edge.
    let terms = rect(&h, PanelId::TERMS);
    let b = h.at_exact("b.txt");
    h.drag(b, egui::pos2(terms.right() - 20.0, terms.center().y));
    h.frames(2);
    let editors = h.app.panels_of(Region::Editor);
    assert_eq!(editors.len(), 2, "a new editor");
    let new = *editors.iter().find(|p| **p != editor).unwrap();
    assert_eq!(shows(&h, new.n).as_deref(), Some("b.txt"), "showing the tab dragged");
    assert_eq!(shows(&h, editor.n).as_deref(), Some("a.txt"), "the old one went on to another tab");
    let r = rect(&h, new);
    assert!(r.left() > terms.left() && r.right() <= terms.right() + 1.0, "beside the terminal, in its room: {r:?} {terms:?}");
    assert_eq!(h.app.win.editor_focus, new.n, "the new one is the one commands go to");
    assert_eq!(h.app.win.editor.tabs.len(), 2, "the tabs are the same two");
    // The side panel's Git view, down into the editor.
    let side = PanelId::first(Region::Side);
    let first = rect(&h, editor);
    let git = h.texts.iter().find(|(t, r)| t == "Git" && rect(&h, side).contains(r.center())).map(|(_, r)| r.center()).expect("the Git view's tab");
    h.drag(git, egui::pos2(first.center().x, first.bottom() - 20.0));
    h.frames(2);
    let sides = h.app.panels_of(Region::Side);
    assert_eq!(sides.len(), 2, "a new side panel");
    let new_side = *sides.iter().find(|p| **p != side).unwrap();
    assert_eq!(h.app.win.state.side_tabs.get(&new_side.n), Some(&crate::app::SideTab::Git), "showing Git");
    assert_eq!(h.app.win.state.side_tabs.get(&side.n), Some(&crate::app::SideTab::Files), "the old one still on Files");
    assert!(rect(&h, new_side).top() > first.top(), "below the editor");
    // Along its strip, a side view moves nowhere.
    let tabs = |h: &Harness, p: PanelId| {
        let r = rect(h, p);
        let mut v: Vec<(String, f32)> = h.texts.iter().filter(|(t, tr)| ["Files", "Git", "Commands"].contains(&t.as_str()) && r.contains(tr.center()) && tr.top() < r.top() + 30.0).map(|(t, tr)| (t.clone(), tr.left())).collect();
        v.sort_by(|a, b| a.1.total_cmp(&b.1));
        v.into_iter().map(|t| t.0).collect::<Vec<_>>()
    };
    let before = tabs(&h, side);
    let files = h.texts.iter().find(|(t, r)| t == "Files" && rect(&h, side).contains(r.center())).map(|(_, r)| r.center()).unwrap();
    h.drag(files, files + egui::vec2(120.0, 0.0));
    h.frames(2);
    assert_eq!(tabs(&h, side), before, "the views keep their order");
    assert_eq!(h.app.panels_of(Region::Side).len(), 2, "no panel for a drag along the strip");
    // A tab not open (one seen whole), dragged off and let go in the middle of its own
    // editor: nothing, and the editor back on the tab it showed.
    open_text(&mut h, "c.txt", "this is c\n");
    let eds = h.app.panels_of(Region::Editor).len();
    let own = h.app.panels_of(Region::Editor).into_iter().find(|p| h.app.win.editor_shows.get(&p.n).is_some_and(|(_, f)| f.ends_with("c.txt"))).unwrap();
    let r = rect(&h, own);
    let b = h.seen_texts().into_iter().find(|(t, tr)| (t == "a.txt" || t == "b.txt") && tr.width() > 20.0 && r.contains(tr.center())).map(|(_, tr)| tr.center()).expect("a tab seen in that editor");
    h.drag(b, r.center());
    h.frames(2);
    assert_eq!(h.app.panels_of(Region::Editor).len(), eds, "the middle of its own editor: no new one");
    assert_eq!(shows(&h, own.n).as_deref(), Some("c.txt"), "back on the tab it showed");
    // Near its own editor's edge: a new one beside it, the old one back on c.
    let b = h.seen_texts().into_iter().find(|(t, tr)| (t == "a.txt" || t == "b.txt") && tr.width() > 20.0 && r.contains(tr.center())).map(|(_, tr)| tr.center()).unwrap();
    h.drag(b, egui::pos2(r.right() - 10.0, r.center().y));
    h.frames(2);
    assert_eq!(h.app.panels_of(Region::Editor).len(), eds + 1, "its own edge: split");
    assert_eq!(shows(&h, own.n).as_deref(), Some("c.txt"), "the old one shows what it showed before the drag");
}

/// A pane alone has a title bar as a split one does: its title (host,
/// folder, program), without zoom or close buttons; split, they come.
#[test]
fn a_lone_pane_has_a_title_bar() {
    let mut h = Harness::new(json!({}));
    h.frames(3);
    let (id, pr) = h.app.win.pane_rects[0];
    let title = h.app.model.panes[&id].title();
    let in_bar = |h: &Harness, pr: egui::Rect| h.texts.iter().any(|(t, r)| r.top() < pr.top() + 24.0 && (r.left() - pr.left() - 28.0).abs() < 1.0 && t.starts_with(&title));
    assert!(in_bar(&h, pr), "its title above it: {title}");
    assert!(!h.icons.iter().any(|(t, _)| t.starts_with("zoom this pane") || t.starts_with("close pane")), "nothing to zoom or close alone");
    h.app.split(true);
    h.frames(3);
    assert!(h.icons.iter().any(|(t, _)| t.starts_with("zoom this pane")), "split: its buttons");
}

#[test]
fn the_search_tab_searches_as_typed() {
    use crate::editfind::MatchMode;
    let (mut h, _dir) = tree_harness();
    side_tab(&mut h, "Search");
    h.app.win.side.grep_mode = MatchMode::Text;
    h.app.win.side.grep_icase = true;
    h.frames(1);
    // The hits of a search asked with what is set now, done.
    let n = |h: &Harness| {
        let done = h.app.win.side.grep_key == h.app.grep_key_now() && !h.app.win.side.grep_busy;
        h.app.win.side.grep.as_ref().filter(|_| done).and_then(|g| g["hits"].as_array().map(|a| a.len()))
    };
    let field = h.at(MatchMode::Text.line_hint());
    h.click(field);
    let job = h.app.win.side.grep_job;
    h.type_text("needle");
    assert!(h.wait_for(20.0, |h| n(h) == Some(2)), "found without Enter");
    assert_eq!(h.app.win.side.grep_job, job + 1, "one search for the six keys");
    assert!(h.shows("2 matches"));
    // Ignore case off: searched again.
    h.click_text("ignore case");
    assert!(h.wait_for(20.0, |h| n(h) == Some(1)), "the case counts now");
    // A regex half typed: said under the field, nothing toasted.
    h.app.win.side.grep_mode = MatchMode::Regex;
    h.click(field);
    h.type_text("(");
    assert!(h.wait_for(5.0, |h| h.app.win.side.grep_err.is_some()), "the error");
    h.frames(1);
    assert!(h.shows("unclosed group"), "under the field: {:?}", h.app.win.side.grep_err);
    assert!(h.app.win.toasts.is_empty(), "not toasted: {:?}", h.app.win.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    h.key(Key::Backspace, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| n(h) == Some(1) && h.app.win.side.grep_err.is_none()), "gone with the (");
    // A glob: anywhere in the line, the part marked.
    h.app.win.side.grep_mode = MatchMode::Glob;
    h.app.win.side.grep_icase = true;
    retype(&mut h, "print*here");
    assert!(h.wait_for(20.0, |h| n(h) == Some(1)), "a part of a line");
    let hit = h.app.win.side.grep.as_ref().unwrap()["hits"][0].clone();
    let line = hit[2].as_str().unwrap();
    let marks: Vec<&str> = hit[3].as_array().unwrap().iter().map(|m| &line[m[0].as_u64().unwrap() as usize..m[1].as_u64().unwrap() as usize]).collect();
    assert_eq!(marks, ["println!(\"needle here"]);
    // The folder alone changed (the terminal followed, here to another
    // host): not searched again by itself, said; a result still opens on
    // its own host.
    let (host, root) = h.app.win.side.root.clone().unwrap();
    let focused = h.ctx.memory(|m| m.focused());
    h.app.win.side.root = Some(("elsewhere".into(), format!("{root}/elsewhere")));
    h.frames(30);
    assert!(h.app.win.side.grep_key.as_ref().is_some_and(|k| k.1 == root) && h.app.win.side.grep.as_ref().is_some_and(|g| g["hits"].as_array().is_some_and(|a| a.len() == 1)), "not searched again, the results kept");
    assert!(h.shows("Enter or Search to search here"), "said");
    assert_eq!(h.ctx.memory(|m| m.focused()), focused, "the field kept the keyboard (the line said above it moved its id)");
    h.click(h.at("needle here"));
    assert!(h.wait_for(10.0, |h| h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).any(|f| f.host == host && f.path.ends_with(".rs") && !f.loading)), "opened on its own host");
    h.app.win.side.root = Some((host, root));
    h.frames(2);
    h.click(h.at_exact("print*here"));
    // Emptied: no results, at once.
    h.key(Key::A, Modifiers::COMMAND);
    h.key(Key::Backspace, Modifiers::NONE);
    h.frames(2);
    assert!(h.app.win.side.grep_q.is_empty() && h.app.win.side.grep.is_none() && !h.app.win.side.grep_busy && !h.shows("matches"));
}

/// Two searches one after the other: what the second found is shown, the
/// first's answer (stopped, or there first) not over it. While one goes
/// on: its seconds and Stop, which asks its host to stop it, and what it
/// found so far.
#[test]
fn a_search_is_replaced_or_stopped() {
    let (mut h, _dir) = tree_harness();
    side_tab(&mut h, "Search");
    let n = |h: &Harness| h.app.win.side.grep.as_ref().and_then(|g| g["hits"].as_array().map(|a| a.len())).unwrap_or(usize::MAX);
    h.app.win.side.grep_icase = true;
    // Both asked at once: the first's answer surely comes, and is passed over.
    h.app.win.side.grep_q = "needle".into();
    h.app.win.actions.push(crate::app::Action::Grep);
    h.frames(1);
    h.app.win.side.grep_q = "Needle two".into();
    h.app.win.actions.push(crate::app::Action::Grep);
    assert!(h.wait_for(20.0, |h| !h.app.win.side.grep_busy), "the second came back");
    for _ in 0..20 {
        h.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(n(&h), 1, "the second's: one line");
    assert_eq!(h.app.win.side.grep.as_ref().unwrap()["hits"][0][2].as_str().map(str::trim), Some("// Needle two"));
    // One going on (as one that takes long): its seconds, and Stop asks it
    // to stop.
    h.app.win.side.grep_busy = true;
    h.app.win.side.grep_on = Some(("local".into(), std::time::Instant::now() - std::time::Duration::from_secs(12)));
    // What it found so far shown, said so (app::tests has how they come).
    h.app.win.side.grep.as_mut().unwrap()["partial"] = json!(true);
    h.frames(1);
    assert!(h.shows("12 s") && h.has("Stop"), "its seconds and Stop");
    assert!(h.shows("1 matches so far") && h.shows("Needle two"), "found so far");
    h.click_text("Stop");
    // (As every request to it, in this PC's log.)
    let logged = || {
        std::fs::read_dir(h.dir.join("logs")).into_iter().flatten().flatten().any(|e| std::fs::read_to_string(e.path()).unwrap_or_default().contains("\"op\":\"grep_stop\""))
    };
    assert!(logged(), "the stop asked of its host");
}

/// A right click in a terminal, set to copy / paste (Windows Terminal's
/// way, weft's default on Windows): copies what is selected and lets it
/// go, pastes the clipboard when nothing is (as any paste); Shift+right-click
/// opens the menu, whose Paste does the same. Set to the menu: the menu.
#[test]
fn a_right_click_copies_or_pastes() {
    let (mut h, _file) = shell_harness();
    let pane = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(30.0, |h| h.shows("word-98")), "printed");
    let sent = |h: &mut Harness| String::from_utf8_lossy(&std::mem::take(&mut h.app.model.panes.get_mut(&pane).unwrap().sent_log)).into_owned();
    h.app.model.settings.right_click = crate::app::RightClick::Paste;
    // Something selected: copied, and let go; no menu.
    let w = cell(&h, "word-98");
    h.clicks(w, 2);
    assert!(h.app.model.panes[&pane].sel.is_some());
    h.copied = None;
    h.right_click(w);
    assert_eq!(h.copied.as_deref(), Some("word-98"), "copied");
    assert!(h.app.model.panes[&pane].sel.is_none() && !h.shows("Copy selection"), "let go, no menu");
    // Nothing selected: the clipboard asked for, and pasted.
    sent(&mut h);
    h.right_click(w);
    assert!(h.app.model.panes[&pane].paste_asked.is_some() && !h.shows("Copy selection"), "the clipboard asked for");
    h.frame_held(vec![Event::Paste("from-right-click".into())], Modifiers::NONE);
    h.frames(1);
    assert!(sent(&mut h).contains("from-right-click"), "pasted");
    // Shift+right-click: the menu; its Paste.
    h.held = Modifiers::SHIFT;
    h.right_click(w);
    h.held = Modifiers::NONE;
    assert!(h.shows("Copy selection") && h.has("Paste"), "the menu with Shift");
    let at = h.at_exact("Paste");
    h.click(at);
    assert!(h.app.model.panes[&pane].paste_asked.is_some(), "the menu's Paste asks the clipboard");
    h.frame_held(vec![Event::Paste("from-the-menu".into())], Modifiers::NONE);
    h.frames(1);
    assert!(sent(&mut h).contains("from-the-menu"), "pasted from the menu");
    // Set to the menu: a right click opens it.
    h.app.model.settings.right_click = crate::app::RightClick::Menu;
    h.right_click(w);
    assert!(h.shows("Copy selection"), "the menu");
    assert_eq!(serde_json::from_value::<crate::app::Settings>(json!({})).unwrap().right_click, if cfg!(windows) { crate::app::RightClick::Paste } else { crate::app::RightClick::Menu }, "as the platform's terminals");
}

/// A terminal tab renamed, typed on the tab (a double click, its menu, the
/// palette): Enter keeps it, Esc leaves it as it was, nothing typed gives
/// its host and folder back (and Enter on them as they were names it
/// nothing); found by it in the tab list; kept with the session, a
/// state.json of before (no name) read as ever.
#[test]
fn a_tab_is_renamed() {
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "session": [{"t": "Pane", "host": "local", "cwd": null}, {"t": "Pane", "host": "local", "cwd": null, "name": "build"}], "sidebar": false}));
    h.frames(3);
    assert_eq!(h.app.win.tabs.len(), 2);
    assert_eq!((h.app.win.tabs[0].name.as_deref(), h.app.win.tabs[1].name.as_deref()), (None, Some("build")), "its name come back");
    assert!(h.shows("build"), "on the tab");
    // A double click: the name selected, typed over, Enter.
    h.double_click(h.at("build"));
    assert_eq!(h.app.win.active_tab, 1, "brought to the front");
    assert!(h.app.win.tabbar.rename.as_ref().is_some_and(|r| r.1 == "build" && r.2), "its field, focused: {:?}", h.app.win.tabbar.rename);
    let pane = h.app.win.tabs[1].active;
    h.app.model.panes.get_mut(&pane).unwrap().sent_log.clear();
    h.type_text("web");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(h.app.win.tabs[1].name.as_deref(), Some("web"));
    let sent = h.app.model.panes[&pane].sent_log.clone();
    assert!(!sent.contains(&b'\r') && !sent.windows(3).any(|w| w == b"web"), "its Enter and name not the shell's: {sent:?}");
    assert!(h.app.win.tabbar.rename.is_none() && h.shows("web") && !h.shows("build"), "the field gone, the name on the tab");
    // Esc: as it was (a window open too: Esc closed it, and the name was kept).
    h.command("rename_tab");
    h.type_text("zzz");
    h.key(Key::Escape, Modifiers::NONE);
    assert_eq!(h.app.win.tabs[1].name.as_deref(), Some("web"), "Esc leaves it");
    assert!(h.app.win.tabbar.rename.is_none());
    h.command("help");
    h.command("rename_tab");
    h.type_text("zzz");
    h.key(Key::Escape, Modifiers::NONE);
    assert_eq!(h.app.win.tabs[1].name.as_deref(), Some("web"), "Esc leaves it, Help open");
    h.key(Key::Escape, Modifiers::NONE);
    // The tabs after it stay clear of it while it is renamed (wider then).
    h.app.win.active_tab = 0;
    h.command("rename_tab");
    assert!(h.app.win.tabbar.rename.is_some());
    let tabs = h.app.win.strip_at.as_ref().map(|s| s.1.clone()).expect("the strip's tabs");
    assert!(tabs[1].left() >= tabs[0].right(), "the next tab not over it: {tabs:?}");
    h.key(Key::Escape, Modifiers::NONE);
    h.app.win.active_tab = 1;
    // Found by its name in the tab list.
    h.command("tab_list");
    h.type_text("we");
    assert!(!h.shows("no tab matches"), "by its name");
    h.key(Key::Escape, Modifiers::NONE);
    // Kept with the session (beside its panes); the other has none.
    h.app.snapshot_window();
    let saved = serde_json::to_value(&h.app.win.state.session).unwrap();
    assert_eq!((saved[1]["name"].as_str(), saved[1]["t"].as_str()), (Some("web"), Some("Pane")), "{saved}");
    assert!(saved[0].get("name").is_none(), "{saved}");
    // Nothing typed: its host and folder again.
    h.command("rename_tab");
    h.key(Key::Backspace, Modifiers::NONE);
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(h.app.win.tabs[1].name, None, "named nothing");
    // Enter on its host and folder as they were: still none (they follow
    // the folder it is in).
    h.app.win.active_tab = 0;
    h.command("rename_tab");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(h.app.win.tabs[0].name, None, "not named its folder");
    // Its menu.
    h.right_click(h.app.win.tabbar.strip.map(|s| s.0.left_center() + egui::vec2(40.0, 0.0)).unwrap());
    h.click_text("Rename tab\u{2026}");
    assert!(h.app.win.tabbar.rename.as_ref().is_some_and(|r| r.2), "from its menu");
    h.type_text("one");
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(h.app.win.tabs[0].name.as_deref(), Some("one"));
}

#[test]
fn a_tab_moves_between_windows() {
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "session": [{"t": "Pane", "host": "local", "cwd": null}], "sidebar": false}));
    h.frames(3);
    h.app.new_tab("local", None);
    h.frames(2);
    assert_eq!(h.app.win.tabs.len(), 2);
    let moved = h.app.win.tabs[1].active;
    // The tab menu: the second tab to a new window, its session the same.
    h.app.move_tab(1, None);
    h.frames(2);
    assert_eq!((h.app.win.tabs.len(), h.app.others.len()), (1, 1), "one tab left here, a window made");
    let no = h.app.others[0].win_no;
    assert_eq!(h.app.others[0].tabs.len(), 1);
    assert_eq!(h.app.others[0].tabs[0].active, moved, "the same pane");
    assert!(h.app.model.panes.contains_key(&moved), "its session goes on");
    assert_eq!(h.app.window_names().len(), 1, "listed for Move to window");
    // Drawn as a window of its own: its tab bar, its terminal.
    h.shown = Some(no);
    h.frames(3);
    assert!(h.app.others.iter().any(|w| w.win_no == no) && h.app.win.win_no == 0, "App back to the main window after its frame");
    // weft's own dialogs (one for all windows) in one window: the main
    // one here (no window had the keyboard when it opened).
    h.app.open_settings_window(Default::default());
    h.frames(2);
    assert!(!h.has("Settings"), "not in the other window too: {:?}", h.texts.iter().map(|t| t.0.clone()).take(40).collect::<Vec<_>>());
    h.shown = None;
    h.frames(2);
    assert!(h.has("Settings"), "in the main one");
    h.app.model.settings_window = None;
    h.shown = Some(no);
    h.frames(2);
    // A file opened there goes to its editor, not the main window's.
    let dir = std::env::temp_dir().join(format!("weft-tab-moves-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("w.txt"), "in the other window\n").unwrap();
    let path = dir.join("w.txt").display().to_string().replace('\\', "/");
    h.app.with_win(0, |a| a.open_file("local", &path, 0));
    let shows = |h: &Harness, w: &crate::window::WindowView| w.editor.tabs.iter().filter(|t| h.app.model.docs[t.doc].path == path).count();
    assert!(h.wait_for(10.0, |h| shows(h, &h.app.others[0]) == 1 && !h.app.model.docs.iter().any(|(_, d)| d.loading)), "opened there");
    assert_eq!(shows(&h, &h.app.win), 0, "not in the main window");
    // Opened again from the main window: a tab here too, on the same
    // document (one text, saved once; typed in one, seen in both).
    h.app.open_file("local", &path, 1);
    assert_eq!((shows(&h, &h.app.win), shows(&h, &h.app.others[0])), (1, 1), "a tab in each");
    assert_eq!(h.app.model.docs.iter().filter(|(_, d)| d.path == path).count(), 1, "one document");
    let id = h.app.win.editor.tabs[h.app.win.editor.active].doc;
    h.app.model.docs[id].text.push_str("typed here
");
    assert_eq!(h.app.others[0].editor.tabs.iter().map(|t| h.app.model.docs[t.doc].text.clone()).next().unwrap(), "in the other window
typed here
");
    // Its tab closed here: the document stays, the other window shows it.
    h.app.model.docs[id].dirty = true;
    h.app.close_files(h.app.win.editor.active, crate::app::CloseWhich::This);
    assert!(h.app.model.docs.iter().any(|(i, d)| i == id && d.dirty), "kept, unsaved, for the other window");
    assert!(!h.app.win.toasts.iter().any(|t| t.text.contains("discarded")), "nothing was discarded");
    // What its terminal says goes to that window too (a notice: its toast).
    h.app.handle_term_event(moved, crate::term::TermEvent::Notify("from the other".into()));
    assert!(h.app.others[0].toasts.iter().any(|t| t.text.contains("from the other")), "its toast");
    assert!(!h.app.win.toasts.iter().any(|t| t.text.contains("from the other")), "not the main window's");
    // Its tab back to the main window: the window, empty, closes; the
    // session goes on. (Its file saved: unsaved, it would be asked about,
    // another_windows_unsaved_file_is_asked_about_and_saved.)
    h.app.model.docs[id].dirty = false;
    h.app.with_win(0, |a| a.move_tab(0, Some(0)));
    h.shown = None;
    h.frames(2);
    assert_eq!((h.app.win.tabs.len(), h.app.others.len()), (2, 0), "back, the window gone");
    assert!(h.app.model.panes.contains_key(&moved), "still the same session");
    // Dragged out of the window and let go of: a new window there; onto
    // another window's tab bar: there, between the tabs it was dropped
    // between.
    h.app.drop_tab_at(1, egui::pos2(3000.0, 3000.0), egui::vec2(80.0, 46.0));
    h.frames(2);
    assert_eq!((h.app.win.tabs.len(), h.app.others.len()), (1, 1), "a window made");
    assert_eq!(h.app.others[0].window_place, Some(egui::pos2(2920.0, 2954.0)), "where it was let go of");
    let other = h.app.others[0].tabs[0].active;
    h.app.new_tab("local", None);
    h.frames(2);
    let third = h.app.win.tabs[1].active;
    let strip = egui::Rect::from_min_max(egui::pos2(100.0, 50.0), egui::pos2(600.0, 78.0));
    h.app.others[0].strip_at = Some((strip, vec![egui::Rect::from_min_max(egui::pos2(100.0, 50.0), egui::pos2(260.0, 78.0))]));
    h.app.drop_tab_at(1, egui::pos2(120.0, 60.0), egui::vec2(80.0, 46.0));
    h.frames(2);
    assert_eq!(h.app.others[0].tabs.iter().map(|t| t.active).collect::<Vec<_>>(), vec![third, other], "before the tab it was dropped on the left of");
    assert_eq!(h.app.others[0].active_tab, 0);
    // The only tab of the main window stays (its window moves by its title).
    h.app.drop_tab_at(0, egui::pos2(3000.0, 3000.0), egui::vec2(80.0, 46.0));
    assert_eq!((h.app.win.tabs.len(), h.app.others.len()), (1, 1));
    // Both back, the window gone.
    h.app.with_win(0, |a| {
        a.move_tab(0, Some(0));
        a.move_tab(0, Some(0));
    });
    h.frames(2);
    assert_eq!((h.app.win.tabs.len(), h.app.others.len()), (3, 0));
    h.app.close_pane(third);
    h.frames(2);
    // A new window, closed by its ×: its session closed with it.
    h.app.open_window();
    h.frames(2);
    let no = h.app.others[0].win_no;
    let its = h.app.others[0].tabs[0].active;
    h.shown = Some(no);
    h.close_window();
    h.frames(2);
    h.shown = None;
    assert!(h.app.others.is_empty(), "closed");
    assert!(!h.app.model.panes.contains_key(&its), "its session closed");
    assert_eq!(h.app.win.tabs.len(), 2, "the main window's tabs as they were");
    assert!(!h.window_log.iter().any(|c| matches!(c, egui::ViewportCommand::Close)), "weft not closed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn windows_come_back_with_weft() {
    let mut h = Harness::new(json!({"profiles": [{"name": "local", "kind": "local"}], "session": [{"t": "Pane", "host": "local", "cwd": null}], "sidebar": false}));
    h.frames(3);
    h.app.new_tab("local", None);
    h.app.new_tab("local", None);
    h.frames(2);
    h.app.move_tab(2, None);
    h.app.move_tab(1, None);
    h.frames(2);
    assert_eq!((h.app.win.tabs.len(), h.app.others.len()), (1, 2));
    let file = h.dir.join("kept.txt");
    std::fs::write(&file, "kept\n").unwrap();
    let path = file.display().to_string().replace('\\', "/");
    h.app.with_win(1, |a| a.open_file("local", &path, 0));
    assert!(h.wait_for(10.0, |h| h.app.others[1].editor.tabs.iter().any(|t| h.app.model.docs[t.doc].path == path && !h.app.model.docs[t.doc].loading)));
    // weft closed and started again: both windows back, each with its
    // tab and what it had open; the main one as it was.
    h.restart();
    assert_eq!((h.app.win.tabs.len(), h.app.others.len()), (1, 2), "both windows back");
    assert!(h.app.others.iter().all(|w| w.tabs.len() == 1), "a tab each");
    assert!(h.app.others[1].editor.tabs.iter().any(|t| h.app.model.docs[t.doc].path == path), "its file, in that window");
    assert!(h.app.win.editor.tabs.iter().map(|t| &h.app.model.docs[t.doc]).all(|f| f.path != path), "not in the main one");
    // One closed: it does not come back by itself; it is in the list,
    // shown as weft starts, and opened from it.
    let no = h.app.others[0].win_no;
    h.shown = Some(no);
    h.close_window();
    h.frames(2);
    h.shown = None;
    assert_eq!(h.app.others.len(), 1);
    h.restart();
    assert_eq!(h.app.others.len(), 1, "the closed one gone");
    assert!(h.shows("Closed windows") && h.shows("1 tab"), "{:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    let at = h.at_exact("Open");
    h.click(at);
    assert_eq!((h.app.others.len(), h.app.others[1].tabs.len()), (2, 1), "opened again");
    assert!(h.app.win.closed_windows.is_none(), "no other: the list closed");
    h.restart();
    assert!(h.app.others.len() == 2 && h.app.win.closed_windows.is_none());
    // Two closed: all at once.
    for _ in 0..2 {
        h.shown = Some(h.app.others[0].win_no);
        h.close_window();
        h.frames(2);
        h.shown = None;
    }
    h.command("closed_windows");
    h.click_text("Open all");
    assert!(h.app.others.len() == 2 && h.app.others.iter().any(|w| w.editor.tabs.iter().any(|t| h.app.model.docs[t.doc].path == path)), "with its file");
    // Forgotten: nothing to open.
    h.shown = Some(h.app.others[0].win_no);
    h.close_window();
    h.frames(2);
    h.shown = None;
    h.command("closed_windows");
    h.click_text("Forget");
    h.frames(2);
    assert!(h.shows("no closed windows") && h.app.others.len() == 1);
}
