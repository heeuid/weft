//! Terminals held on their host: with a host made up in Python (every
//! system), and with the real agent and tmux where there is one.

use super::*;
use crate::testkit::{py, Harness};
use egui::{Key, Modifiers};
use serde_json::json;
use std::path::{Path, PathBuf};

/// A host whose agent holds shells as remote/agent.py does with tmux:
/// each one's text in a file, so that it outlives the agent. Its shell
/// says "ran <command>"; `die` ends the connection, `exit` the shell.
const HOST: &str = r#"
import base64, json, os, re, sys, time
d = sys.argv[1]
inp = sys.stdin.buffer
inp.read(int(inp.readline()))
PROMPT = "\x1b]133;A\x07$ \x1b]133;B\x07"
def say(o):
    sys.stdout.write(json.dumps(o) + "\n"); sys.stdout.flush()
def log(o):
    with open(os.path.join(d, "log"), "a") as f: f.write(json.dumps(o) + "\n")
def b64(s): return base64.b64encode(s.encode()).decode()
def scr(name): return os.path.join(d, name + ".scr")
def read(name):
    with open(scr(name), newline="") as f: return f.read()
def out(sid, name, s):
    with open(scr(name), "a", newline="") as f: f.write(s)
    say({"event": "term", "sid": sid, "out": b64(s)})
with open(os.path.join(d, "starts"), "a") as f: f.write("x")
if os.path.exists(os.path.join(d, "slow")): time.sleep(float(open(os.path.join(d, "slow")).read() or 1.5))
if os.path.exists(os.path.join(d, "down")):
    sys.stderr.write(open(os.path.join(d, "down")).read()); sys.exit(255)
say({"id": 0, "ok": True, "event": "ready", "home": "/home/u", "user": "u", "host": "h", "os": "linux", "pid": 1})
names, typed = {}, {}
for raw in inp:
    r = json.loads(raw); op, sid = r["op"], r.get("sid")
    if op.startswith("term"): log(r)
    if op == "term_open":
        name = r["name"]; new = not os.path.exists(scr(name))
        if os.path.exists(os.path.join(d, "none")):
            say({"id": r["id"], "ok": True, "none": "tmux is not installed there"}); continue
        if new and r["only"]:
            say({"id": r["id"], "ok": True, "gone": True}); continue
        names[sid], typed[sid] = name, ""
        say({"id": r["id"], "ok": True, "new": new})
        if new and os.path.exists(os.path.join(d, "quits")):
            os.remove(os.path.join(d, "quits"))
            say({"event": "term", "sid": sid, "open": {"new": True, "meta": {}}})
            say({"event": "term", "sid": sid, "end": "", "gone": True, "opened": True}); continue
        if new:
            open(scr(name), "w").close()
            say({"event": "term", "sid": sid, "open": {"new": True, "version": "3.4", "meta": {"pane_pid": 77}}})
            out(sid, name, PROMPT)
        else:
            text = re.sub("\x1b]133;[^\x07]*\x07", "", read(name)).split("\r\n")
            say({"event": "term", "sid": sid, "open": {"new": False, "version": "3.4", "idle": text[-1] == "$ ", "cwd": "/home/u/there", "screen": b64("\n".join(text)), "history": "", "main": "",
                 "meta": {"pane_pid": 77, "pane_width": r["cols"], "pane_height": r["rows"], "history_size": 0, "cursor_flag": 1, "wrap_flag": 1, "cursor_x": len(text[-1]), "cursor_y": len(text) - 1}}})
    elif op == "term_send" and "data" in r:
        for c in base64.b64decode(r["data"]).decode():
            name = names[sid]
            if c != "\r":
                typed[sid] += c; out(sid, name, c); continue
            cmd, typed[sid] = typed[sid], ""
            out(sid, name, "\r\n\x1b]133;C\x07")
            if cmd == "taken":
                say({"event": "term", "sid": sid, "end": "detached (from session x)", "gone": False, "opened": True}); break
            if cmd == "behind":
                say({"event": "term", "sid": sid, "end": "too far behind", "gone": False, "opened": True}); break
            if cmd == "hang": break
            if cmd == "exit":
                os.remove(scr(name)); say({"event": "term", "sid": sid, "end": "", "gone": True, "opened": True}); break
            if cmd == "die":
                with open(scr(name), "a", newline="") as f: f.write("done while away\r\n$ ")
                os._exit(3)
            out(sid, name, "ran " + cmd + "\r\n\x1b]133;D;0\x07" + PROMPT)
    elif op == "term_close":
        if os.path.exists(os.path.join(d, "noclose")):
            say({"id": r["id"], "ok": False, "error": "tmux did not end it"}); continue
        if r["idle"] and os.path.exists(scr(r["name"]) + ".att"):
            say({"id": r["id"], "ok": True, "attached": True}); continue
        if r["kill"] and os.path.exists(scr(r["name"])): os.remove(scr(r["name"]))
        say({"id": r["id"], "ok": True})
    elif op == "term_list":
        say({"id": r["id"], "ok": True, "terms": [{"name": f[:-4], "since": 1700000000, "attached": os.path.exists(scr(f[:-4]) + ".att") and not os.path.exists(os.path.join(d, "stale")), "pid": 1, "command": "sleeper", "cwd": "/w"} for f in sorted(os.listdir(d)) if f.endswith(".scr")]})
    elif "id" in r:
        say({"id": r["id"], "ok": False, "error": "not here"})
"#;

fn harness(name: &str, more: Value) -> (Harness, PathBuf) {
    let dir = std::env::temp_dir().join(format!("weft-held-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("host.py");
    std::fs::write(&script, HOST).unwrap();
    let pty = "print('PLAIN', flush=True)\nimport time\ntime.sleep(60)";
    let prof = json!({"name": "far", "kind": "custom", "pty": [py(), "-u", "-c", pty], "agent": [py(), "-u", script.display().to_string(), dir.display().to_string()]});
    let mut set = json!({"profiles": [prof], "session": [{"t": "Pane", "host": "far", "cwd": null}], "end_shells": []});
    for (k, v) in more.as_object().unwrap() {
        set[k] = v.clone();
    }
    (Harness::new(set), dir)
}

fn pane(h: &Harness) -> &Pane {
    &h.app.model.panes[&h.app.active_pane_id().unwrap()]
}

fn text(h: &Harness) -> String {
    let t = &pane(h).term;
    t.lines_text(t.first_line(), t.end_line())
}

fn run(h: &mut Harness, cmd: &str) {
    h.app.win.focus_term = true;
    h.frames(1);
    h.type_text(cmd);
    h.key(Key::Enter, Modifiers::NONE);
}

fn asked(dir: &Path, op: &str) -> Vec<Value> {
    let log = std::fs::read_to_string(dir.join("log")).unwrap_or_default();
    // (Its last line may be half written yet.)
    log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v["op"] == op).collect()
}

fn at_prompt(h: &Harness) -> bool {
    pane(h).hold.as_ref().is_some_and(|h| h.state == HeldState::Open) && pane(h).term.at_prompt()
}

/// weft closed and started again: the same shell with its text, its
/// command blocks and folder; closing its tab ends it there.
#[test]
fn a_held_terminal_is_there_after_a_restart() {
    let (mut h, dir) = harness("restart", json!({}));
    assert!(h.wait_for(20.0, at_prompt), "opened: {}", text(&h));
    run(&mut h, "make s3cret");
    assert!(h.wait_for(10.0, |h| text(h).contains("ran make s3cret") && at_prompt(h)));
    let name = pane(&h).hold.as_ref().unwrap().name.clone();
    h.restart();
    assert!(h.wait_for(20.0, at_prompt), "back: {}", text(&h));
    // Lit; a click on it opens where it is set.
    let (light, tip) = h.app.held_light().unwrap();
    assert!(light == HeldLight::On && tip.starts_with("In tmux 3.4 on far\n"), "{tip}");
    let at = h.at_exact("tmux");
    h.click(at);
    h.frames(1);
    assert_eq!(h.app.model.shells.window.as_ref().and_then(|w| w.keep), Some(true));
    h.app.model.shells.window = None;
    let opens = asked(&dir, "term_open");
    assert_eq!((opens.len(), &opens[1]["name"], &opens[1]["only"]), (2, &json!(name), &json!(true)));
    assert!(asked(&dir, "term_close").is_empty(), "weft closed: its shell left");
    assert_eq!(text(&h).trim_end(), "$ make s3cret\nran make s3cret\n$");
    let t = &pane(&h).term;
    let b = &t.blocks[0];
    assert_eq!((b.command.as_str(), b.exit, t.block_output(b).as_str()), ("make s3cret", Some(0), "ran make s3cret"));
    assert_eq!(t.cwd.as_deref(), Some("/home/u/there"));
    assert!(t.bracketed_paste, "lines pasted at its prompt do not run one by one");
    run(&mut h, "again");
    assert!(h.wait_for(10.0, |h| text(h).contains("ran again") && at_prompt(h)));
    // Recorded once each, not once more as it came back.
    let records = std::fs::read_dir(h.dir.join("records")).map(|d| d.flatten().map(|f| std::fs::read_to_string(f.path()).unwrap_or_default()).collect::<String>()).unwrap_or_default();
    assert_eq!((records.matches("ran make s3cret").count(), records.matches("ran again").count()), (1, 1), "{records}");
    // What is typed and shown there is not in the agent's log.
    for f in std::fs::read_dir(h.dir.join("logs")).unwrap().flatten() {
        let log = std::fs::read_to_string(f.path()).unwrap_or_default();
        assert!(!log.contains("term_send") && !log.contains("\"out\""), "{}: {log}", f.path().display());
    }
    let kept = kept_path(&h.app.model.data, &name);
    h.app.save_settings();
    assert!(kept.exists());
    h.app.close_pane(h.app.active_pane_id().unwrap());
    assert!(h.wait_for(10.0, |_| !asked(&dir, "term_close").is_empty()));
    assert_eq!((&asked(&dir, "term_close")[0]["name"], &asked(&dir, "term_close")[0]["kill"]), (&json!(name), &json!(true)));
    assert!(!kept.exists(), "nothing of it left here");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The connection lost: said, tried again, and what the shell did
/// meanwhile is there. Nothing typed meanwhile is sent late.
#[test]
fn a_held_terminal_comes_back_with_its_connection() {
    let (mut h, dir) = harness("link", json!({}));
    assert!(h.wait_for(20.0, at_prompt));
    run(&mut h, "ls");
    assert!(h.wait_for(10.0, |h| text(h).contains("ran ls") && at_prompt(h)));
    std::fs::write(dir.join("down"), "u@far: Permission denied (publickey,password).").unwrap();
    run(&mut h, "die");
    assert!(h.wait_for(10.0, |h| text(h).contains("the connection was lost")), "{}", text(&h));
    assert!(!pane(&h).exited);
    assert_eq!(h.app.held_light().unwrap().0, HeldLight::Waiting);
    // It wants a password: asked for once, not tried over and over.
    h.app.reconnect("far");
    assert!(h.wait_for(10.0, |h| text(h).contains("asks for a password")), "{}", text(&h));
    let starts = || std::fs::read_to_string(dir.join("starts")).unwrap().len();
    let tried = starts();
    assert!(!h.wait_for(4.0, |_| starts() > tried), "not tried by itself");
    assert!(h.wait_for(5.0, |h| h.app.model.auth.prompt.is_some()));
    h.app.model.auth.prompt = None;
    h.type_text("x");
    // Let in again: Enter goes back to it; what is typed while it is
    // on its way (another Enter would run a line left there) is not.
    std::fs::remove_file(dir.join("down")).unwrap();
    std::fs::write(dir.join("slow"), "").unwrap();
    h.app.win.focus_term = true;
    h.key(Key::Enter, Modifiers::NONE);
    h.frames(2);
    assert_eq!(h.app.model.conns["far"].status, ConnStatus::Connecting);
    h.type_text("late");
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, at_prompt), "{}", text(&h));
    assert_eq!(text(&h).trim_end(), "$ ls\nran ls\n$ die\ndone while away\n$");
    let blocks: Vec<(String, Option<i32>)> = pane(&h).term.blocks.iter().map(|b| (b.command.clone(), b.exit)).collect();
    assert_eq!(blocks, [("ls".into(), Some(0)), ("die".into(), None), (String::new(), None)]);
    // Its shell ended (`exit`): as any terminal's.
    run(&mut h, "exit");
    assert!(h.wait_for(10.0, |h| pane(h).exited) && pane(&h).hold.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Several terminals of a host that went: it is tried for all of them
/// at once, less and less often, and all come back.
#[test]
fn a_host_is_tried_once_for_all_its_terminals() {
    let (mut h, dir) = harness("many", json!({}));
    assert!(h.wait_for(20.0, at_prompt));
    for _ in 0..3 {
        h.app.new_tab("far", None);
        assert!(h.wait_for(20.0, at_prompt));
    }
    let starts = || std::fs::read_to_string(dir.join("starts")).unwrap().len();
    std::fs::write(dir.join("down"), "ssh: connect to host far: Network is unreachable").unwrap();
    let before = starts();
    run(&mut h, "die");
    assert!(h.wait_for(10.0, |_| starts() > before), "tried again by itself");
    // (At once, as for any host, and 3 seconds after; the next 6 later.)
    assert!(!h.wait_for(5.0, |_| starts() > before + 2), "for all of them, not for each: {}", starts() - before);
    std::fs::remove_file(dir.join("down")).unwrap();
    assert!(h.wait_for(20.0, |h| h.app.model.panes.values().all(|p| p.hold.as_ref().is_some_and(|h| h.state == HeldState::Open))));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Another weft took it: this one's tab, closed or opened again with
/// weft, leaves it to the other.
#[test]
fn a_shell_another_weft_has_is_left_to_it() {
    let (mut h, dir) = harness("taken", json!({}));
    assert!(h.wait_for(20.0, at_prompt));
    let name = pane(&h).hold.as_ref().unwrap().name.clone();
    run(&mut h, "taken");
    assert!(h.wait_for(10.0, |h| text(h).contains("opened in another weft") && pane(h).exited));
    assert!(h.app.held_light().unwrap().1.contains("open in another weft now"));
    h.restart();
    assert!(h.wait_for(20.0, at_prompt));
    assert_ne!(pane(&h).hold.as_ref().unwrap().name, name, "a shell of its own");
    run(&mut h, "taken");
    assert!(h.wait_for(10.0, |h| pane(h).exited));
    h.app.new_tab("far", None);
    assert!(h.wait_for(20.0, at_prompt));
    h.app.close_pane(*h.app.model.panes.iter().find(|(_, p)| p.exited).unwrap().0);
    h.frames(20);
    assert!(asked(&dir, "term_close").is_empty(), "not ended there");
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Close weft and end its remote terminals": asked where something runs,
/// ended there, then closed; the tabs open with new shells. Not while the
/// host is away. Closed as usual they go on.
#[test]
fn weft_closes_and_ends_what_it_holds() {
    let (mut h, dir) = harness("endquit", json!({}));
    assert!(h.wait_for(20.0, at_prompt));
    h.app.new_tab("far", None);
    assert!(h.wait_for(20.0, at_prompt));
    let shells = || std::fs::read_dir(&dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "scr")).count();
    assert_eq!(shells(), 2);
    h.restart();
    assert!(h.wait_for(20.0, at_prompt) && shells() == 2, "closed as usual: they go on");
    assert!(h.wait_for(20.0, |h| h.app.held_open().len() == 2));
    // The host away: said, nothing done.
    std::fs::write(dir.join("down"), "no route").unwrap();
    run(&mut h, "die");
    assert!(h.wait_for(20.0, |h| matches!(h.app.model.conns["far"].status, ConnStatus::Failed(_))));
    h.app.run_command_id("end_shells_and_quit");
    assert!(h.app.model.held.quitting.is_none() && h.app.win.toasts.iter().any(|t| t.text.contains("far is not connected")));
    std::fs::remove_file(dir.join("down")).unwrap();
    h.app.reconnect("far");
    assert!(h.wait_for(20.0, |h| h.app.model.panes.values().all(|p| p.hold.as_ref().is_some_and(|h| h.state == HeldState::Open))));
    // One that is not ended: said, weft stays, and it is there to go on.
    std::fs::write(dir.join("noclose"), "").unwrap();
    h.window_log.clear();
    h.app.run_command_id("end_shells_and_quit");
    assert!(h.wait_for(20.0, |h| h.app.win.toasts.iter().any(|t| t.text.contains("weft stays open: 2 remote shells were not ended"))));
    assert!(!h.window_log.iter().any(|c| matches!(c, egui::ViewportCommand::Close)) && !h.app.model.quit_confirmed);
    assert!(h.wait_for(20.0, at_prompt), "{}", text(&h));
    run(&mut h, "after");
    assert!(h.wait_for(10.0, |h| text(h).contains("ran after") && at_prompt(h)), "{}", text(&h));
    std::fs::remove_file(dir.join("noclose")).unwrap();
    // Something runs: asked first; Cancel ends nothing.
    let id = h.app.active_pane_id().unwrap();
    let p = h.app.model.panes.get_mut(&id).unwrap();
    p.term.feed(&mut p.parser, b"\x1b[?1049h");
    h.app.run_command_id("end_shells_and_quit");
    h.frames(3);
    assert!(h.shows("End the remote terminals and close weft?") && h.shows("a full-screen program"));
    h.click(h.at("Cancel (Esc)"));
    h.frames(3);
    assert!(h.app.model.held.quitting.is_none() && !h.app.model.quit_confirmed);
    assert_eq!(shells(), 2, "not yet");
    let closes = asked(&dir, "term_close").len();
    h.app.run_command_id("end_shells_and_quit");
    h.frames(3);
    h.window_log.clear();
    h.click(h.at("End and close anyway"));
    assert!(h.wait_for(20.0, |h| h.window_log.iter().any(|c| matches!(c, egui::ViewportCommand::Close))));
    assert_eq!((shells(), asked(&dir, "term_close").len()), (0, closes + 2));
    h.restart();
    assert!(h.wait_for(20.0, at_prompt), "{}", text(&h));
    assert!(h.app.win.tabs.len() == 2 && !text(&h).contains("had ended"), "its tabs, new shells: {}", text(&h));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What is typed while a new terminal is waited for is not lost where it
/// becomes an ordinary one: no tmux there, or an agent slow to come (said,
/// waited for once).
#[test]
fn typed_while_a_terminal_is_waited_for() {
    let pty = "import sys\nprint('PLAIN', flush=True)\nfor l in sys.stdin: print('GOT ' + l.strip(), flush=True)";
    let (mut h, dir) = harness("typed", json!({"session": []}));
    for p in h.app.model.settings.profiles.iter_mut().filter(|p| p.name == "far") {
        if let crate::host::HostKind::Custom { pty: a, .. } = &mut p.kind {
            *a = vec![py().to_string(), "-u".into(), "-c".into(), pty.into()];
        }
    }
    std::fs::write(dir.join("none"), "").unwrap();
    h.app.model.notices.read();
    h.app.new_tab("far", None);
    run(&mut h, "early");
    assert!(h.wait_for(20.0, |h| text(h).contains("GOT early")), "{}", text(&h));
    assert!(h.app.model.notices.unread().is_none(), "nothing new to go and see");
    std::fs::write(dir.join("slow"), "60").unwrap();
    h.app.model.held.patience = Some(std::time::Duration::from_secs(3));
    h.app.reconnect("far");
    h.app.new_tab("far", None);
    run(&mut h, "slow one");
    assert!(h.wait_for(2.9, |h| text(h).contains("connecting to far")), "{}", text(&h));
    assert!(h.wait_for(20.0, |h| text(h).contains("GOT slow one")), "{}", text(&h));
    let at = std::time::Instant::now();
    h.app.new_tab("far", None);
    assert!(h.wait_for(20.0, |h| text(h).contains("PLAIN")) && at.elapsed().as_secs_f32() < 2.5, "not waited for again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Its link to tmux broken (output faster than the line is): the same
/// shell again, not taken for another weft's.
#[test]
fn a_broken_link_to_a_held_shell_is_made_again() {
    let (mut h, dir) = harness("behind", json!({}));
    assert!(h.wait_for(20.0, at_prompt));
    let name = pane(&h).hold.as_ref().unwrap().name.clone();
    // At once after it opened: not over and over.
    run(&mut h, "behind");
    assert!(h.wait_for(10.0, |h| pane(h).exited && text(h).contains("Enter goes back to it")), "{}", text(&h));
    h.key(Key::Enter, Modifiers::NONE);
    assert!(h.wait_for(20.0, |h| pane(h).hold.as_ref().is_some_and(|h| h.state == HeldState::Open && h.name == name && !h.moved)));
    assert!(h.wait_for(6.0, |h| pane(h).hold.as_ref().unwrap().since.elapsed().as_secs() >= 5));
    run(&mut h, "behind");
    assert!(h.wait_for(20.0, |h| asked(&dir, "term_open").len() == 3 && !pane(h).exited && pane(h).hold.as_ref().is_some_and(|h| h.state == HeldState::Open && h.name == name && !h.moved)), "{}", text(&h));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The shell chosen for the host ends as it starts: its login shell.
#[test]
fn a_chosen_shell_that_does_not_start_when_held() {
    let (mut h, dir) = harness("quits", json!({"end_shells": ["far", "x"], "remote_shells": {"far": "broken"}}));
    std::fs::write(dir.join("quits"), "").unwrap();
    h.app.set_holds("far", true);
    h.app.new_tab("far", None);
    assert!(h.wait_for(20.0, at_prompt), "{}", text(&h));
    assert!(h.app.win.toasts.iter().any(|t| t.text.contains("broken, did not start")));
    assert!(h.app.model.shells.choice_off.contains("far"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A host that cannot hold any: an ordinary terminal, said once. One
/// whose agent cannot get in: the same, there to log in.
#[test]
fn a_host_without_tmux_gets_an_ordinary_terminal() {
    let (mut h, dir) = harness("none", json!({"end_shells": ["far", "x"]}));
    assert!(h.wait_for(20.0, |h| text(h).contains("PLAIN")), "off: as it was");
    assert!(asked(&dir, "term_open").is_empty());
    let x11: crate::host::Profile = serde_json::from_value(json!({"name": "x", "kind": "ssh", "target": "x", "x11": true})).unwrap();
    h.app.model.settings.profiles.push(x11);
    assert!(h.app.x11_not_held("x") && !h.app.x11_not_held("far"));
    let said = |h: &Harness, what: &str| h.app.model.notices.found("", false).filter(|n| n.text.contains("its terminals end when weft closes") && n.text.contains(what)).count();
    assert_eq!(said(&h, ""), 0, "off: nothing said");
    h.frames(2);
    assert_eq!(h.app.held_light().unwrap().0, HeldLight::Off);
    assert!(h.has("tmux"), "in the status bar");
    assert!(h.app.held_light().unwrap().1.contains("turned off for far"));
    h.app.set_holds("x", true);
    let mut p = Pane::new(900, "x", None);
    h.app.start_pty(&mut p);
    assert!(p.hold.is_none() && said(&h, "X11 forwarding") == 1);
    std::fs::write(dir.join("none"), "").unwrap();
    h.app.set_holds("far", true);
    for n in 1..3 {
        h.app.new_tab("far", None);
        assert!(h.wait_for(20.0, |h| text(h).contains("PLAIN")), "{}", text(&h));
        assert!(pane(&h).hold.is_none());
        let (light, why) = h.app.held_light().unwrap();
        assert!(light == HeldLight::Off && why.contains("tmux is not installed"), "{why}");
        assert_eq!((asked(&dir, "term_open").len(), said(&h, "tmux is not installed")), (n, 1));
    }
    std::fs::write(dir.join("down"), "u@far: Permission denied (password).").unwrap();
    // (Not tried once more as a terminal gets in: that came among the
    // tries counted below, now and then.)
    h.app.model.agent_retried.insert("far".into());
    h.app.reconnect("far");
    h.app.new_tab("far", None);
    assert!(h.wait_for(20.0, |h| text(h).contains("PLAIN")), "{}", text(&h));
    assert_eq!(said(&h, "not let in there yet"), 1, "another reason: said too");
    // The next one: at once, the host not knocked at again.
    let tries = || std::fs::read_to_string(dir.join("starts")).unwrap().len();
    let was = tries();
    h.app.new_tab("far", None);
    assert!(h.wait_for(20.0, |h| text(h).contains("PLAIN")), "{}", text(&h));
    assert_eq!(tries(), was);
    // This PC's terminals: nothing to say.
    h.app.new_tab("local", None);
    h.frames(2);
    assert!(h.app.held_light().is_none() && !h.has("tmux"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A window of this weft closed: its shell goes on, back with the window
/// from "Closed windows…", or ended as it is forgotten. Its last tab
/// closed is a tab closed: the shell ended, no window kept.
#[test]
fn a_closed_windows_shells_go_on() {
    let (mut h, dir) = harness("window", json!({"confirm_running": true}));
    assert!(h.wait_for(20.0, at_prompt));
    h.app.new_tab("far", None);
    assert!(h.wait_for(20.0, at_prompt));
    let name = pane(&h).hold.as_ref().unwrap().name.clone();
    let its = dir.join(format!("{name}.scr"));
    let close = |h: &mut Harness| {
        h.shown = Some(h.app.others[0].win_no);
        h.close_window();
        h.frames(2);
        h.shown = None;
        assert!(h.app.others.is_empty(), "closed, nothing asked");
    };
    let kept = |h: &Harness| crate::instances::closed(&h.app.model.data).unwrap();
    let shown = |h: &Harness| h.app.held_shown().iter().filter(|s| s.1 == name).count();
    let back = |h: &Harness| h.app.others.first().and_then(|w| h.app.model.panes.get(&w.tabs[0].active)).and_then(|p| p.hold.as_ref()).map(|k| (k.name.clone(), k.state == HeldState::Open));
    run(&mut h, "hang");
    let id = h.app.active_pane_id().unwrap();
    assert!(h.wait_for(10.0, |h| h.app.running_in(id).is_some()));
    h.app.move_tab(1, None);
    h.frames(2);
    close(&mut h);
    assert!(its.exists() && h.app.model.notices.found("its 1 remote shell goes on", false).count() == 1);
    // For another weft it is closed, and not open too, from then on.
    let id = kept(&h)[0].id.clone();
    let state = h.dir.join("state.json");
    let was = std::fs::read_to_string(&state).unwrap();
    let (_, open_now) = crate::instances::take_closed(&h.app.model.data, &id, "another").unwrap().unwrap();
    assert!(!open_now.iter().any(|s| s.1 == name), "{open_now:?}");
    std::fs::write(&state, was).unwrap();
    h.app.list_held("far");
    assert!(h.wait_for(10.0, |h| matches!(h.app.model.held.there.get("far"), Some(Ok(all)) if all.iter().any(|t| t.name == name && t.kept))));
    // Told of as weft starts, and opened again: the same shell.
    h.restart();
    assert!(h.app.others.is_empty() && h.shows("1 remote shell left running"));
    let at = h.at_exact("Open");
    h.click(at);
    assert!(h.wait_for(20.0, |h| back(h) == Some((name.clone(), true))), "the same shell: {:?}", back(&h));
    assert!(kept(&h).is_empty());
    // Closed as it is being opened: let go of once it is.
    let sid = {
        let id = h.app.others[0].tabs[0].active;
        let k = h.app.model.panes.get_mut(&id).unwrap().hold.as_mut().unwrap();
        k.state = HeldState::Opening;
        k.sid
    };
    close(&mut h);
    h.app.held_event("far", json!({"sid": sid, "open": {}}));
    let let_go = || asked(&dir, "term_close").iter().filter(|r| r["sid"] == sid && r["kill"] == false).count();
    assert!(h.wait_for(10.0, |_| let_go() == 2), "{:?}", asked(&dir, "term_close"));
    // Its shell opened elsewhere since: shown there only.
    h.app.open_held("far", &name);
    assert!(h.wait_for(20.0, |h| pane(h).hold.as_ref().is_some_and(|k| k.state == HeldState::Open)));
    let id = kept(&h)[0].id.clone();
    h.app.reopen_closed(&id);
    assert!(h.app.others.is_empty() && kept(&h).is_empty() && h.app.model.notices.found("open in another window by now", false).count() == 1);
    // A window whose last tab is closed: that shell is ended.
    h.app.new_tab("far", None);
    assert!(h.wait_for(20.0, at_prompt));
    let p = pane(&h);
    let (id, last) = (p.id, dir.join(format!("{}.scr", p.hold.as_ref().unwrap().name)));
    assert!(last.exists());
    h.app.move_tab(2, None);
    h.frames(2);
    h.app.with_win(0, |a| a.close_pane(id));
    assert!(h.wait_for(10.0, |h| h.app.others.is_empty() && !last.exists()), "ended with its tab");
    assert!(kept(&h).is_empty());
    // Not to be kept: it stays open, its shell shown.
    h.app.move_tab(1, None);
    h.frames(2);
    h.app.save_settings();
    let state = h.dir.join("state.json");
    let aside = h.dir.join("aside");
    std::fs::rename(&state, &aside).unwrap();
    std::fs::create_dir(&state).unwrap();
    h.shown = Some(h.app.others[0].win_no);
    h.close_window();
    h.frames(2);
    h.shown = None;
    assert!(h.app.others.len() == 1 && shown(&h) == 1, "it stays");
    assert_eq!(h.app.model.notices.found("The window stays open", true).count(), 1);
    std::fs::remove_dir(&state).unwrap();
    std::fs::rename(&aside, &state).unwrap();
    // Forgotten: its shell ended, at a second press; its host away: left.
    close(&mut h);
    let id = kept(&h)[0].id.clone();
    let state = h.dir.join("state.json");
    let text = std::fs::read_to_string(&state).unwrap();
    let was = std::mem::replace(&mut h.app.model.conns.get_mut("far").unwrap().status, ConnStatus::Failed("away".into()));
    h.app.forget_closed(&id);
    assert!(kept(&h).is_empty() && its.exists() && h.app.model.notices.found("the shells the window had there may go on", false).count() == 1);
    h.app.model.conns.get_mut("far").unwrap().status = was;
    std::fs::write(&state, text).unwrap();
    h.command("closed_windows");
    h.click_text("Forget");
    assert!(kept(&h).len() == 1 && its.exists());
    h.click_text("End 1 shell: press again");
    assert!(h.wait_for(10.0, |h| kept(h).is_empty() && !its.exists()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Its host restarted while weft was away: a new shell, said. Those
/// left there are listed in "Shells…", opened and ended from it.
#[test]
fn shells_left_on_a_host_are_listed() {
    let gone = json!({"t": "Pane", "host": "far", "cwd": null, "held": "w-gone"});
    let (mut h, dir) = harness("list", json!({"session": [gone]}));
    assert!(h.wait_for(20.0, |h| text(h).contains("a new one") && at_prompt(h)), "{}", text(&h));
    assert_ne!(pane(&h).hold.as_ref().unwrap().name, "w-gone");
    std::fs::write(dir.join("w-left.scr"), "$ left here\r\n$ ").unwrap();
    h.app.open_shells_window();
    assert!(h.wait_for(10.0, |h| h.shows("Held there now") && h.shows("open here")));
    assert_eq!(h.app.model.held.there["far"].as_ref().unwrap().len(), 2);
    // (The window settled: its first frames are laid out again.)
    h.frames(5);
    let at = h.at_exact("Open");
    h.click(at);
    assert!(h.wait_for(10.0, |h| text(h).contains("left here") && at_prompt(h)), "{}", text(&h));
    assert_eq!(h.app.win.tabs.len(), 2);
    std::fs::write(dir.join("w-more.scr"), "$ ").unwrap();
    h.app.list_held("far");
    assert!(h.wait_for(10.0, |h| h.has("End")));
    // Its tables use the window's width, whatever it was before: a folder
    // that fits is whole, nothing is a word wide.
    let size = std::mem::replace(&mut h.size, egui::vec2(1500.0, 1600.0));
    h.frames(8);
    for by in [0.0, 300.0, -350.0, 250.0] {
        let edge = |h: &Harness| h.ctx.memory(|m| m.area_rect(egui::Id::new("Shells"))).unwrap();
        // (Tall too: the rows looked at are not under its edge.)
        let at = edge(&h).right_bottom() - egui::vec2(1.0, 1.0);
        h.drag(at, at + egui::vec2(by, if by == 0.0 { 400.0 } else { 0.0 }));
        h.frames(8);
        let w = edge(&h);
        assert!(h.has("/w"), "{by}: the folder whole");
        let missing = h.find("the w* helper").unwrap();
        assert!(missing.height() < 20.0 || missing.width() > w.width() * 0.25, "{by}: {missing:?} in {w:?}");
        assert!(h.find("works as a plain").or(h.find("local (macOS, Linux), remote")).unwrap().right() <= w.right(), "{by}: in the window");
    }
    h.size = size;
    h.frames(8);
    let at = h.at_exact("End");
    h.click(at);
    assert!(h.wait_for(10.0, |_| !dir.join("w-more.scr").exists()));
    assert!(dir.join("w-left.scr").exists());
    // Those no weft shows, all at once: at a second press.
    for n in ["w-a.scr", "w-b.scr"] {
        std::fs::write(dir.join(n), "$ ").unwrap();
    }
    h.app.list_held("far");
    assert!(h.wait_for(10.0, |h| h.has("End all 2 not open")));
    h.frames(5);
    h.click(h.at_exact("End all 2 not open"));
    h.frames(3);
    assert!(dir.join("w-a.scr").exists(), "not yet");
    h.click(h.at_exact("End 2 shells: press again"));
    assert!(h.wait_for(10.0, |_| !dir.join("w-a.scr").exists() && !dir.join("w-b.scr").exists()));
    assert!(dir.join("w-left.scr").exists(), "open here: left");
    // One another weft took up since the list was read: left to it.
    std::fs::write(dir.join("stale"), "").unwrap();
    for n in ["w-c.scr", "w-d.scr", "w-d.scr.att"] {
        std::fs::write(dir.join(n), "$ ").unwrap();
    }
    h.app.list_held("far");
    assert!(h.wait_for(10.0, |h| h.has("End all 2 not open")));
    h.frames(5);
    h.click(h.at_exact("End all 2 not open"));
    h.frames(3);
    h.click(h.at_exact("End 2 shells: press again"));
    assert!(h.wait_for(10.0, |_| !dir.join("w-c.scr").exists()));
    h.frames(10);
    assert!(dir.join("w-d.scr").exists(), "in use");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The real agent and a real tmux, where there is one (Linux, macOS):
/// weft gone and back, a program that takes the whole screen, a shell
/// ended.
#[cfg(unix)]
#[test]
fn a_terminal_held_by_a_real_tmux() {
    let there = std::process::Command::new("tmux").arg("-V").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    if there.is_empty() {
        assert!(std::env::var_os("CI").is_none(), "CI has a tmux (ci.yml)");
        eprintln!("no tmux here: not tried");
        return;
    }
    // Not the user's own weft's tmux: a socket folder of its own.
    let dir = PathBuf::from(format!("/tmp/weft-tmux-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // However the test ends, no tmux of it is left.
    struct Ended(PathBuf);
    impl Drop for Ended {
        fn drop(&mut self) {
            let _ = std::process::Command::new("tmux").args(["-L", "weft", "kill-server"]).env("TMUX_TMPDIR", &self.0).output();
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _ended = Ended(dir.clone());
    let env = format!("TMUX_TMPDIR={}", dir.display());
    std::fs::write(dir.join("key1"), "KEY1").unwrap();
    let keys = format!("SSH_AUTH_SOCK={}/key1", dir.display());
    let host = json!({"name": "far", "kind": "custom", "pty": ["env", env, "sh", "-c"], "agent": ["env", env, keys, "sh", "-c"]});
    let mut h = Harness::new(json!({"profiles": [host], "session": [{"t": "Pane", "host": "far", "cwd": null}], "end_shells": [], "remote_shells": {"far": "bash"}}));
    let ready = |h: &Harness| pane(h).hold.as_ref().is_some_and(|h| h.state == HeldState::Open) && pane(h).term.at_prompt();
    assert!(h.wait_for(30.0, ready), "{there}: {}", text(&h));
    let said = there.trim().trim_start_matches("tmux ").to_string();
    let tip = |h: &Harness| h.app.held_light().unwrap().1;
    assert!(tip(&h).starts_with(&format!("In tmux {said} on far\n")), "{there}: {}", tip(&h));
    // What a list of processes shows of it is short, and what the shell
    // was started with is not left in it, nor in what tmux gives others.
    let ps = std::process::Command::new("ps").args(["-ax", "-o", "command="]).output().unwrap().stdout;
    let ps = String::from_utf8_lossy(&ps).to_string();
    let its: Vec<&str> = ps.lines().filter(|l| l.contains("tmux") && l.contains(&pane(&h).hold.as_ref().unwrap().name)).collect();
    assert!(!its.is_empty() && its.iter().all(|l| l.len() < 2500), "{its:?}");
    run(&mut h, "echo left[$(env | grep -c WEFT_CMD)$(command tmux -L weft show-environment -g | grep -c WEFT_CMD)$(command tmux -L weft show-environment | grep -c WEFT_CMD=)]");
    assert!(h.wait_for(10.0, |h| text(h).contains("left[000]") && ready(h)), "{}", text(&h));
    // A `tmux` typed there is the user's, not weft's.
    run(&mut h, "echo in[$TMUX$TMUX_PANE$TERM_PROGRAM]");
    assert!(h.wait_for(10.0, |h| text(h).contains("in[]") && ready(h)), "{}", text(&h));
    // Many at once (two at the same time end tmux 3.4).
    for _ in 0..5 {
        h.app.new_tab("far", None);
    }
    let open = |h: &Harness| h.app.model.panes.values().filter(|p| p.hold.as_ref().is_some_and(|h| h.state == HeldState::Open) && p.term.at_prompt() && !p.exited).count();
    assert!(h.wait_for(30.0, |h| open(h) == 6), "{} of 6", open(&h));
    let mut others: Vec<usize> = h.app.model.panes.keys().copied().collect();
    others.sort();
    for id in others.drain(1..) {
        h.app.close_pane(id);
    }
    run(&mut h, "x=41; echo $((x+1))-\u{d55c}\u{ae00}");
    assert!(h.wait_for(10.0, |h| text(h).contains("42-\u{d55c}\u{ae00}") && ready(h)), "{}", text(&h));
    run(&mut h, "for i in $(seq 1 200); do echo line$i; done");
    assert!(h.wait_for(10.0, |h| text(h).contains("line200") && ready(h)));
    let was = text(&h);
    h.restart();
    assert!(h.wait_for(30.0, ready), "back: {}", text(&h));
    assert_eq!(text(&h).trim_end(), was.trim_end(), "its text as it was");
    assert!(tip(&h).contains(&said), "one gone back to: {}", tip(&h));
    assert_eq!(pane(&h).term.blocks.iter().filter(|b| b.exit == Some(0)).count(), 4);
    run(&mut h, "echo still$x");
    assert!(h.wait_for(10.0, |h| text(h).contains("still41") && ready(h)), "the same shell: {}", text(&h));
    // Its tmux meddled with by hand: the session renamed, the window split.
    let tm = |args: &[&str]| assert!(std::process::Command::new("tmux").args(["-L", "weft"]).args(args).env("TMUX_TMPDIR", &dir).status().unwrap().success(), "{args:?}");
    let name = pane(&h).hold.as_ref().unwrap().name.clone();
    tm(&["rename-session", "-t", &name, "theirs"]);
    run(&mut h, "echo renamed$x");
    assert!(h.wait_for(10.0, |h| text(h).contains("renamed41") && ready(h)), "typed in it still: {}", text(&h));
    tm(&["split-window", "-t", "theirs", "echo THEIRS; sleep 1000"]);
    run(&mut h, "echo split$x");
    assert!(h.wait_for(10.0, |h| text(h).contains("split41") && ready(h)), "{}", text(&h));
    h.restart();
    assert!(h.wait_for(30.0, ready), "found again: {}", text(&h));
    run(&mut h, "echo found$x");
    assert!(h.wait_for(10.0, |h| text(h).contains("found41") && ready(h)), "the same shell: {}", text(&h));
    assert!(!text(&h).contains("THEIRS"), "not the other's: {}", text(&h));
    // The ssh agent of the connection there is now, by a name that stays.
    run(&mut h, "echo key[$SSH_AUTH_SOCK][$(cat $SSH_AUTH_SOCK)]");
    assert!(h.wait_for(10.0, |h| text(h).contains("weft-ssh-auth][KEY1]") && ready(h)), "{}", text(&h));
    let link = std::fs::read_dir(&dir).unwrap().flatten().map(|d| d.path().join("weft-ssh-auth")).find(|p| p.is_symlink()).unwrap();
    std::fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(dir.join("gone"), &link).unwrap();
    h.restart();
    assert!(h.wait_for(30.0, ready), "{}", text(&h));
    run(&mut h, "echo again[$(cat $SSH_AUTH_SOCK)]");
    assert!(h.wait_for(10.0, |h| text(h).contains("again[KEY1]") && ready(h)), "{}", text(&h));
    // Its shell ends, the other's goes on: ended all the same.
    let first = h.app.active_pane_id().unwrap();
    run(&mut h, "exit");
    assert!(h.wait_for(10.0, |h| h.app.model.panes.get(&first).is_none_or(|p| p.exited)), "{}", text(&h));
    tm(&["kill-server"]);
    h.app.new_tab("far", None);
    if h.app.model.panes.contains_key(&first) {
        h.app.close_pane(first);
    }
    assert!(h.wait_for(30.0, ready), "{}", text(&h));
    run(&mut h, "echo still41");
    assert!(h.wait_for(10.0, |h| text(h).contains("still41") && ready(h)), "{}", text(&h));
    // A full screen program, and the shell's screen under it.
    run(&mut h, "printf '\\033[?1049h\\033[2J\\033[HFULL'; sleep 1000; printf '\\033[?1049l'");
    assert!(h.wait_for(10.0, |h| pane(h).term.alt_active));
    h.restart();
    assert!(h.wait_for(30.0, |h| pane(h).term.alt_active && pane(h).term.screen[0].text().starts_with("FULL")));
    assert!(pane(&h).term.running() && text(&h).contains("still41"));
    h.app.win.focus_term = true;
    h.key(Key::C, Modifiers::CTRL);
    assert!(h.wait_for(10.0, |h| h.app.active_pane().is_some_and(|p| !p.term.running())), "{}", text(&h));
    // (Stopped, it left the other screen on.)
    run(&mut h, "printf '\\033[?1049l'");
    assert!(h.wait_for(10.0, |h| !pane(h).term.alt_active && ready(h)), "{}", text(&h));
    // A program that ends by itself leaves the shell where it was.
    run(&mut h, "printf '\\033[?1049h'; sleep 4; printf '\\033[?1049l'");
    assert!(h.wait_for(10.0, |h| pane(h).term.alt_active));
    h.restart();
    assert!(h.wait_for(30.0, |h| pane(h).term.alt_active));
    assert!(h.wait_for(15.0, |h| !pane(h).term.alt_active && ready(h)));
    let t = pane(&h).term.lines_text(pane(&h).term.first_line(), pane(&h).term.cursor_abs() + 1);
    let last: Vec<&str> = t.lines().rev().take(2).collect();
    assert!(last[1].contains("sleep 4") && !last[0].contains("sleep"), "its prompt on a line of its own: {last:?}");
    h.app.close_pane(h.app.active_pane_id().unwrap());
    let left = || std::process::Command::new("tmux").args(["-L", "weft", "ls"]).env("TMUX_TMPDIR", &dir).output().is_ok_and(|o| o.status.success());
    assert!(h.wait_for(10.0, |_| !left()), "its shell ended with its tab");
}
