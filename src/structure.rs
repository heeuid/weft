//! The structure docs/architecture.md sets (0.2 layers, 0.3 requests, 0.6
//! egui ids), checked: a change that goes around it fails here, as a test
//! with no row fails doccheck.

use std::path::{Path, PathBuf};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The .rs files under `dir` (relative to the workspace), with their text
/// up to their tests (a file's `#[cfg(test)] mod` comes last).
fn sources(dir: &str) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    crate::doccheck::rust_files(&root().join(dir), &mut files);
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
            let code = match text.find("#[cfg(test)]\nmod ") {
                Some(i) => text[..i].to_string(),
                None => text,
            };
            (p, code)
        })
        .collect()
}

/// The app's own code, its test-only files left out.
fn app_sources() -> Vec<(PathBuf, String)> {
    sources("src").into_iter().filter(|(p, _)| !["regress.rs", "testkit.rs", "doccheck.rs", "structure.rs", "tests.rs"].iter().any(|f| p.ends_with(f))).collect()
}

fn rel(p: &Path) -> String {
    p.strip_prefix(root()).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

/// weft-core (terminals, hosts, git) is under any UI: no egui in it.
#[test]
fn weft_core_draws_nothing() {
    let toml = std::fs::read_to_string(root().join("crates/weft-core/Cargo.toml")).unwrap();
    assert!(!toml.lines().any(|l| l.trim_start().starts_with("egui") || l.trim_start().starts_with("eframe")), "weft-core depends on egui");
    let uses: Vec<String> = sources("crates/weft-core/src").iter().filter(|(_, t)| t.contains("egui::") || t.contains("use egui") || t.contains("eframe")).map(|(p, _)| rel(p)).collect();
    assert!(uses.is_empty(), "weft-core uses egui: {uses:?}");
}

/// The model (what weft has one of) draws nothing: it holds egui's context
/// only to ask for a frame.
#[test]
fn the_model_does_not_draw() {
    const DRAWING: &[&str] = &["Ui", "Painter", "egui::Area", "egui::Window", "CentralPanel", "SidePanel", "TopBottomPanel", ".show("];
    for (p, text) in sources("src").into_iter().filter(|(p, _)| p.ends_with("model.rs") || p.ends_with("store.rs")) {
        for w in DRAWING {
            let word = |c: char| c.is_alphanumeric() || c == '_';
            let found = text.match_indices(w).any(|(i, _)| !text[..i].chars().next_back().is_some_and(word) && !text[i + w.len()..].chars().next().is_some_and(word));
            assert!(!found, "{} draws ({w})", rel(&p));
        }
    }
}

/// egui's memory is every window's: an id is named with `win.id(..)` (the
/// window's number in it), never a bare `Id::new("..")`. (One app-wide
/// cache, the laid-out texts kept by their own ids, is meant to be shared.)
#[test]
fn egui_ids_carry_the_window() {
    const SHARED: &[&str] = &["Id::new(\"kept-galleys\")"];
    let mut bare = Vec::new();
    for (p, text) in app_sources() {
        for (i, _) in text.match_indices("Id::new(\"") {
            let end = text[i..].find(')').map(|e| i + e + 1).unwrap_or(text.len());
            let call = &text[i..end];
            if !SHARED.contains(&call) {
                bare.push(format!("{}: {call}", rel(&p)));
            }
        }
    }
    assert!(bare.is_empty(), "ids with no window in them (use win.id(..)): {bare:#?}");
}

/// weft closes by its main window: a Close sent while another window is
/// drawn would close only that one (and a restart leave the old weft).
#[test]
fn weft_closes_by_its_main_window() {
    let to_this: Vec<String> = app_sources().iter().filter(|(_, t)| t.contains("send_viewport_cmd(egui::ViewportCommand::Close)")).map(|(p, _)| rel(p)).collect();
    assert!(to_this.is_empty(), "Close sent to the window being drawn (send it to ViewportId::ROOT): {to_this:?}");
}

/// Requests to an agent are `weft_core::agent::Op`s: the app builds no
/// `{"op": ..}` JSON of its own.
#[test]
fn requests_are_typed() {
    let built: Vec<String> = app_sources().iter().filter(|(_, t)| t.contains("json!({\"op\"")).map(|(p, _)| rel(p)).collect();
    assert!(built.is_empty(), "agent requests built as JSON (make an agent::Op): {built:?}");
}
