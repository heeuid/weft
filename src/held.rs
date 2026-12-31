//! Terminals held on their host by tmux (weft_core::held): the pane is one
//! as any, its other end is not ssh in a console but the host's agent. weft
//! closed, or the connection gone, its shell goes on there; the pane comes
//! back to it. Nothing of tmux's own is seen.

use crate::app::{App, Pane, Pending, ToastKind};
use crate::host::ConnStatus;
use crate::pty::{HeldEnds, Pty};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use weft_core::agent::Op;
use weft_core::held::Asked;
use weft_core::term::kept::Kept;
use weft_core::term::BlockState;

/// Tells the panes' openings apart (one opened again is another: what was
/// still coming for the one before is not its).
static NEXT_SID: AtomicU64 = AtomicU64::new(1);

/// How long between tries at a host whose connection was lost.
const RETRY: [u64; 4] = [3, 6, 12, 30];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HeldState {
    /// For its host's agent to be there.
    Waiting,
    /// Asked for.
    Opening,
    Open,
}

/// A pane whose shell its host holds.
pub struct Hold {
    /// The session's name there: kept with the tab.
    pub name: String,
    pub sid: u64,
    pub state: HeldState,
    /// It was there before (this weft started again, the link was lost):
    /// not to become another, ordinary terminal unasked.
    pub back: bool,
    ends: HeldEnds,
    /// What weft knew of it as the connection was lost (else what it wrote
    /// down of it: `kept_path`), and the terminal's state last written.
    kept: Option<Kept>,
    written: Option<u64>,
    /// Another weft has it now: not this one's to end, nor to take back
    /// unasked.
    pub moved: bool,
    /// Its size, asked for while it was not open.
    size: Option<(u16, u16)>,
    /// The tmux that holds it, as it says itself ("3.4").
    version: Option<String>,
    /// What was last said of its host not being there.
    said: Said,
    /// When it was asked for; once open, when it was opened.
    since: Instant,
    /// It is written in it that its host is waited for.
    told: bool,
}

/// How long a new terminal waits for its host's agent before it is an
/// ordinary one.
const PATIENCE: Duration = Duration::from_secs(15);

/// Shells being ended as weft closes (their panes); `failed`: why, too.
pub struct Quitting {
    since: Instant,
    asked: Vec<usize>,
    done: Vec<usize>,
    failed: Vec<(usize, String)>,
    lost: Vec<(String, String)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Said {
    Nothing,
    Retrying,
    /// It is not tried again by itself.
    Stopped,
}

impl Hold {
    /// Tabs saved with it go back to it.
    pub fn is_kept(&self) -> bool {
        self.back && !self.moved
    }

    /// What was typed while it was not there, let go: typed at nothing, it
    /// is not sent late (an Enter would run the line left there). Whether
    /// an Enter was in it.
    fn drop_keys(&mut self) -> bool {
        let mut enter = false;
        while let Ok(a) = self.ends.asked.try_recv() {
            match a {
                Asked::Keys(k) => enter |= k.contains(&b'\r'),
                Asked::Size(c, r) => self.size = Some((c, r)),
            }
        }
        enter
    }
}

/// How the status bar shows whether a terminal is held.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HeldLight {
    On,
    Waiting,
    Off,
}

/// Tries at a host whose connection was lost: one count for all of its
/// terminals.
pub struct Retry {
    tries: usize,
    at: Option<Instant>,
}

/// A host that turns weft away until the user does something: tried over
/// and over, some lock out who does.
fn turned_away(why: &str) -> bool {
    ["Permission denied", "Too many authentication failures", "Host key verification failed", "REMOTE HOST IDENTIFICATION"].iter().any(|w| why.contains(w))
}

/// How Notifications say it of a host.
pub fn not_held_said(host: &str) -> String {
    format!("{host}: its terminals end when weft closes or the connection is lost: ")
}

const NOT_YET: &str = "weft's agent is not there yet; those opened once it is go on";

/// Why a terminal is not held where weft's agent does not run.
fn no_agent(why: &str) -> String {
    let why = first_line(why);
    if turned_away(why) {
        format!("weft's agent is not let in there yet ({why}); those opened once it is go on")
    } else {
        format!("weft's agent is not running there ({why})")
    }
}

/// Where what weft knows of one is written down while it is held.
fn kept_path(data: &crate::host::DataDir, name: &str) -> std::path::PathBuf {
    data.path("held").join(format!("{}.json", crate::host::safe_name(name)))
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or_default()
}

/// A name for a new one: no other weft's, whenever it was.
fn new_name() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("w{t:x}-{:x}-{:x}", std::process::id(), NEXT_SID.fetch_add(1, Ordering::Relaxed))
}

fn decode(v: &Value) -> Vec<u8> {
    use base64::Engine;
    v.as_str().and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok()).unwrap_or_default()
}

/// What came for it and is not shown yet, shown: before what is kept of
/// it, or said below it.
fn catch_up(p: &mut Pane) {
    let Some(pty) = p.pty.as_mut() else { return };
    let read: Vec<u8> = pty.read_parts().into_iter().flat_map(|part| part.2).collect();
    let mut bytes = p.sync.push(&read, Instant::now());
    bytes.extend(p.sync.take());
    p.term.feed(&mut p.parser, &bytes);
    p.term.replies.clear();
}

/// weft's own word in a terminal, dim, on a line of its own.
fn note(p: &mut Pane, text: &str) {
    catch_up(p);
    p.term.feed(&mut p.parser, format!("\r\n\x1b[0;2m\u{2014} {text} \u{2014}\x1b[0m\r\n").as_bytes());
}

/// A shell a host holds, as its agent tells ("Shells…").
#[derive(Clone, Debug, PartialEq)]
pub struct HeldThere {
    pub name: String,
    pub since: u64,
    /// Some weft shows it now.
    pub attached: bool,
    /// It is a closed window's ("Closed windows…").
    pub kept: bool,
    pub command: String,
    pub cwd: String,
}

impl App {
    /// What weft knows of each, written down (`now`: before this returns).
    /// Not its commands where commands are not to be recorded.
    pub fn write_held(&mut self, now: bool) {
        let commands = self.model.settings.records.commands.on;
        let mut out = Vec::new();
        for p in self.model.panes.values_mut() {
            let Some(h) = p.hold.as_mut().filter(|h| h.state == HeldState::Open && h.back && !p.exited) else { continue };
            if h.written == Some(p.term.generation) {
                continue;
            }
            h.written = Some(p.term.generation);
            let mut kept = p.term.keep();
            if !commands {
                kept.blocks.clear();
            }
            out.push((h.name.clone(), kept));
        }
        if out.is_empty() {
            return;
        }
        let out: Vec<_> = out.into_iter().map(|(n, k)| (kept_path(&self.model.data, &n), k)).collect();
        let data = self.model.data.clone();
        let write = move || {
            for (path, kept) in out {
                let _ = path.parent().map(std::fs::create_dir_all);
                let text = serde_json::to_string(&kept).unwrap_or_default();
                if let Err(e) = crate::store::write_whole(&path, &text) {
                    data.log(&format!("{}: {e}", path.display()));
                }
            }
        };
        if now {
            write();
        } else {
            std::thread::spawn(write);
        }
    }

    /// Whether terminals on `host` are asked to be held there.
    pub fn holds(&self, host: &str) -> bool {
        !self.model.settings.end_shells.iter().any(|h| h == host) && self.can_hold(host)
    }

    /// Whether they cannot be for its X11 forwarding: that is the ssh's of
    /// each terminal, and ends with it.
    pub fn x11_not_held(&self, host: &str) -> bool {
        matches!(self.profile(host).kind, crate::host::HostKind::Ssh { x11: true, .. })
    }

    /// Whether its terminals can be: a remote host with a POSIX shell.
    pub fn can_hold(&self, host: &str) -> bool {
        use crate::host::HostKind;
        let p = self.profile(host);
        matches!(p.kind, HostKind::Ssh { .. } | HostKind::Custom { .. }) && p.remote_shell().is_posix()
    }

    /// Terminals opened on `host` from now on are held there, or not.
    pub fn set_holds(&mut self, host: &str, on: bool) {
        let end = &mut self.model.settings.end_shells;
        end.retain(|h| h != host);
        if !on {
            end.push(host.to_string());
        }
        self.model.held.not_said.retain(|(h, _)| h != host);
    }

    /// Its agent was tried and is not there: why no terminal is held (a new
    /// one does not wait for another try, nor knock there again).
    pub fn agent_failed(&self, host: &str) -> Option<String> {
        match self.model.conns.get(host).map(|c| &c.status) {
            Some(ConnStatus::Failed(why)) => Some(no_agent(why)),
            Some(ConnStatus::Ready) => None,
            _ => self.model.held.slow.contains(host).then(|| NOT_YET.to_string()),
        }
    }

    /// Start `pane` as one held on its host: `name`, there already, or new.
    pub fn start_held(&mut self, pane: &mut Pane, name: Option<String>) {
        let back = name.is_some();
        let name = name.unwrap_or_else(new_name);
        self.model.data.log(&format!("pane {} [{}] held there as {name}{}", pane.id, pane.host, if back { ", there already" } else { "" }));
        let (pty, ends) = Pty::held();
        pane.pty = Some(pty);
        pane.exited = false;
        pane.spawn_error = None;
        // (What tells a refused ssh command or shell from others: none here.)
        pane.boot_ran = true;
        pane.started_shell = None;
        pane.hold = Some(Hold { name, sid: 0, state: HeldState::Waiting, back, ends, kept: None, written: None, moved: false, size: None, version: None, said: Said::Nothing, since: Instant::now(), told: false });
        if matches!(self.model.conns.get(&pane.host).map(|c| &c.status), Some(ConnStatus::Failed(_))) {
            self.reconnect(&pane.host.clone());
        }
    }

    /// Each frame, before and after the panes are drawn: what they were
    /// typed goes to their hosts, those waiting are opened.
    pub fn held_tick(&mut self) {
        self.quit_once_ended();
        let ids: Vec<usize> = self.model.panes.iter().filter(|(_, p)| p.hold.is_some()).map(|(id, _)| *id).collect();
        for id in ids {
            self.held_pane_tick(id);
        }
    }

    /// A host whose terminals wait for it: tried again when it is time.
    fn retry_host(&mut self, host: &str, why: &str) {
        if turned_away(why) {
            return;
        }
        let now = Instant::now();
        let r = self.model.held.retry.entry(host.to_string()).or_insert(Retry { tries: 0, at: None });
        match r.at {
            None => {
                let wait = Duration::from_secs(RETRY[r.tries.min(RETRY.len() - 1)]);
                (r.tries, r.at) = (r.tries + 1, Some(now + wait));
                self.model.ctx.request_repaint_after(wait);
            }
            Some(at) if now >= at => {
                r.at = None;
                self.reconnect(host);
            }
            Some(at) => self.model.ctx.request_repaint_after(at - now),
        }
    }

    fn held_pane_tick(&mut self, id: usize) {
        let Some(p) = self.model.panes.get_mut(&id).filter(|p| !p.exited) else { return };
        let Some(h) = p.hold.as_mut() else { return };
        let status = self.model.conns.get(&p.host).map(|c| c.status.clone());
        let enter = h.state != HeldState::Open && h.back && h.drop_keys();
        match (h.state, status) {
            (HeldState::Waiting, Some(ConnStatus::Ready)) => self.held_ask(id),
            (HeldState::Waiting, Some(ConnStatus::Failed(why))) if h.back => self.held_wait(id, &why, enter),
            (HeldState::Waiting, Some(ConnStatus::Failed(why))) => {
                // Its login may need the user (a password, a code): an
                // ordinary terminal, as it was, where they are typed.
                self.held_not(id, &no_agent(&why));
            }
            // (A host slow to let weft's agent in: not waited for long.)
            (HeldState::Waiting, _) if !h.back => {
                const QUIET: Duration = Duration::from_millis(1500);
                let waited = h.since.elapsed();
                let most = self.model.held.patience.unwrap_or(PATIENCE);
                if waited >= most {
                    self.model.held.slow.insert(p.host.clone());
                    self.held_not(id, NOT_YET);
                } else if waited >= QUIET && !h.told {
                    h.told = true;
                    let text = format!("connecting to {}: what is typed waits for it", p.host);
                    note(p, &text);
                    self.model.ctx.request_repaint_after(most - waited);
                } else {
                    self.model.ctx.request_repaint_after(if h.told { most } else { QUIET.min(most) }.saturating_sub(waited));
                }
            }
            // (tmux there does not answer.)
            (HeldState::Opening, Some(ConnStatus::Ready)) if !h.back => {
                let most = 2 * PATIENCE;
                if h.since.elapsed() >= most {
                    self.model.held.closing.insert(h.sid, (h.name.clone(), true));
                    self.held_not(id, "tmux there does not answer");
                } else {
                    self.model.ctx.request_repaint_after(most.saturating_sub(h.since.elapsed()));
                }
            }
            (HeldState::Waiting, _) | (HeldState::Opening, Some(ConnStatus::Ready)) => {}
            (HeldState::Open, Some(ConnStatus::Ready)) => self.held_pass_on(id),
            (HeldState::Opening | HeldState::Open, _) => self.held_lost(id),
        }
    }

    /// The link is gone, the shell goes on.
    fn held_lost(&mut self, id: usize) {
        self.held_let_go(id, "the connection was lost: the shell goes on there, and comes back with it");
    }

    /// Taken up again as soon as its host is there, `said` in it meanwhile.
    fn held_let_go(&mut self, id: usize, said: &str) {
        let Some(p) = self.model.panes.get_mut(&id) else { return };
        catch_up(p);
        let kept = p.term.keep();
        let Some(h) = p.hold.as_mut() else { return };
        // (Typed since: at nothing, not sent late.)
        h.drop_keys();
        if h.state == HeldState::Open {
            h.kept = Some(kept);
        }
        (h.state, h.back, h.said) = (HeldState::Waiting, true, Said::Nothing);
        note(p, said);
        self.model.data.log(&format!("pane {id} [{}]: {said}", p.host));
    }

    /// Its host is there: the terminal asked for.
    fn held_ask(&mut self, id: usize) {
        let Some(host) = self.model.panes.get(&id).map(|p| p.host.clone()) else { return };
        let shell = self.shell_choice(&host);
        self.model.held.retry.remove(&host);
        self.model.held.slow.remove(&host);
        let Some(p) = self.model.panes.get_mut(&id) else { return };
        let Some(h) = p.hold.as_mut() else { return };
        if std::mem::take(&mut h.told) {
            // (That it was waited for is not a line of the shell's.)
            let guesses = p.term.show_guesses;
            p.term = crate::term::Term::new(p.term.cols, p.term.rows);
            p.term.show_guesses = guesses;
            p.parser = vte::Parser::new();
        }
        h.sid = NEXT_SID.fetch_add(1, Ordering::Relaxed);
        h.state = HeldState::Opening;
        let sid = h.sid;
        let op = Op::TermOpen {
            sid,
            name: h.name.clone(),
            cols: p.term.cols as u16,
            rows: p.term.rows as u16,
            only: h.back,
            history: p.term.max_history as u32,
            cmd: crate::host::remote_shell_command_with(p.initial_cwd.as_deref(), shell.as_deref()),
        };
        if !h.back {
            (p.started_shell, p.started_at) = (shell, Instant::now());
        }
        self.request(&host, op, Pending::TermOpen { pane: id, sid });
    }

    /// Its host is not there (`why`), its shell is: said, tried again;
    /// `enter`: now.
    fn held_wait(&mut self, id: usize, why: &str, enter: bool) {
        let Some(p) = self.model.panes.get_mut(&id) else { return };
        let host = p.host.clone();
        let Some(h) = p.hold.as_mut() else { return };
        if enter {
            h.said = Said::Nothing;
            self.model.held.retry.remove(&host);
            self.model.auth.prompted.remove(&host);
            self.reconnect(&host);
            return;
        }
        let say = if turned_away(why) { Said::Stopped } else { Said::Retrying };
        if h.said != say && h.said != Said::Stopped {
            h.said = say;
            let how = match say {
                Said::Stopped if why.contains("Permission denied") => "it asks for a password or a code. The shell goes on there. Give the password in the status bar (password\u{2026}), or log in in a new tab of this host; Enter tries again",
                Said::Stopped => "the shell goes on there. Enter tries again",
                _ => "trying again until it is there (Enter: now)",
            };
            note(p, &format!("{host}: {}: {how}", first_line(why)));
        }
        self.retry_host(&host, why);
    }

    /// What it was typed, and its size, to its host.
    fn held_pass_on(&mut self, id: usize) {
        let Some(p) = self.model.panes.get_mut(&id) else { return };
        let (Some(h), Some(c)) = (p.hold.as_mut(), self.model.conns.get_mut(&p.host)) else { return };
        let mut asked: Vec<Asked> = h.size.take().map(|(c, r)| Asked::Size(c, r)).into_iter().collect();
        while let Ok(a) = h.ends.asked.try_recv() {
            match (asked.last_mut(), a) {
                (Some(Asked::Keys(all)), Asked::Keys(more)) => all.extend(more),
                (Some(last @ Asked::Size(..)), a @ Asked::Size(..)) => *last = a,
                (_, a) => asked.push(a),
            }
        }
        for a in asked {
            c.tell(match a {
                Asked::Keys(b) => Op::TermSend { sid: h.sid, data: Some(crate::host::b64_bytes(&b)), cols: None, rows: None },
                Asked::Size(cols, rows) => Op::TermSend { sid: h.sid, data: None, cols: Some(cols), rows: Some(rows) },
            });
        }
    }

    /// Asked to be held, a terminal is not: said, once for each reason (who
    /// takes it to go on closes weft and loses what runs).
    pub fn say_not_held(&mut self, p: &mut Pane, why: &str) {
        p.not_held = Some(why.to_string());
        let (id, host) = (p.id, p.host.as_str());
        self.model.data.log(&format!("pane {id} [{host}] not held there: {why}"));
        if self.model.held.not_said.insert((host.to_string(), why.to_string())) {
            // (Not in the corner: it is so each time weft starts, unasked.)
            self.model.notices.note(&format!("{}{why}", not_held_said(host)), crate::records::now());
        }
    }

    /// The status bar's word on whether the terminal in front goes on
    /// without weft, and why. None: its host's never can.
    pub fn held_light(&self) -> Option<(HeldLight, String)> {
        const ENDS: &str = "This terminal ends when weft closes or the connection is lost.";
        let p = self.active_pane().filter(|p| self.can_hold(&p.host))?;
        let host = &p.host;
        Some(match &p.hold {
            None if p.exited => (HeldLight::Off, "This terminal has ended.".into()),
            Some(h) if p.exited && h.moved => (HeldLight::Off, format!("In tmux on {host}, open in another weft now\nEnter brings it here.")),
            Some(_) if p.exited => (HeldLight::Off, format!("Not connected to its shell, which may still be in tmux on {host}\nEnter tries again.")),
            Some(h) if h.state == HeldState::Open => {
                let version = h.version.as_deref().map(|v| format!(" {v}")).unwrap_or_default();
                (HeldLight::On, format!("In tmux{version} on {host}\nThis terminal goes on when weft closes or the connection is lost."))
            },
            Some(h) if h.back => (HeldLight::Waiting, format!("In tmux on {host}: waiting for the connection\nIts shell goes on there.")),
            Some(_) => (HeldLight::Waiting, "Opening in tmux".into()),
            None => match &p.not_held {
                Some(why) => (HeldLight::Off, format!("Not in tmux: {why}\n{ENDS}")),
                None if self.x11_not_held(host) => (HeldLight::Off, format!("Not in tmux: X11 forwarding is on for {host}\n{ENDS}")),
                None if self.holds(host) => (HeldLight::Off, format!("Not in tmux: opened before it was turned on for {host} (a new terminal will be)\n{ENDS}")),
                None => (HeldLight::Off, format!("Not in tmux: it is turned off for {host} (click to turn it on)\n{ENDS}")),
            },
        })
    }

    /// The host will not hold it: an ordinary terminal, as without this.
    fn held_not(&mut self, id: usize, why: &str) {
        let Some(mut p) = self.model.panes.remove(&id) else { return };
        self.say_not_held(&mut p, why);
        let mut typed: Vec<u8> = Vec::new();
        if let Some(h) = p.hold.take() {
            typed.extend(h.ends.asked.try_iter().flat_map(|a| match a {
                Asked::Keys(k) => k,
                Asked::Size(..) => Vec::new(),
            }));
        }
        p.pty = None;
        self.start_plain(&mut p);
        // Typed while it was waited for: as typed ahead of any ssh.
        if let Some(pty) = p.pty.as_mut().filter(|_| !typed.is_empty()) {
            pty.write(&typed);
            p.lines_sent += typed.iter().filter(|b| **b == b'\r').count() as u32;
        }
        self.model.panes.insert(id, p);
    }

    /// The answer to its opening.
    pub fn on_held_open(&mut self, id: usize, sid: u64, ok: bool, r: &Value, err: String) {
        let Some(p) = self.model.panes.get_mut(&id) else {
            return;
        };
        let Some(h) = p.hold.as_mut().filter(|h| h.sid == sid) else { return };
        if !ok {
            if h.back {
                // (The link again: seen in the next frame. Else it is said.)
                if matches!(self.model.conns.get(&p.host).map(|c| &c.status), Some(ConnStatus::Ready)) {
                    self.held_ends(id, Some(&err), true);
                }
            } else {
                // (No answer in time, say: made after all, it is ended.)
                self.model.held.closing.insert(sid, (h.name.clone(), true));
                self.held_not(id, &err);
            }
        } else if let Some(why) = r["none"].as_str() {
            let why = why.to_string();
            if h.back {
                self.held_ends(id, Some(&why), true);
            } else {
                self.held_not(id, &why);
            }
        } else if r["gone"] == true {
            // Ended while weft was away (its host restarted, `exit`): a new
            // one in its place, said.
            // With text of it on the screen: that stays, as any ended one's.
            let name = h.name.clone();
            let _ = std::fs::remove_file(kept_path(&self.model.data, &name));
            if self.model.panes.get(&id).is_some_and(|p| p.hold.as_ref().is_some_and(|h| h.kept.is_some())) {
                self.held_ends(id, Some("the shell held there had ended (the host restarted, or it was closed): Enter starts a new one"), false);
                return;
            }
            let Some(mut p) = self.model.panes.remove(&id) else { return };
            p.hold = None;
            self.start_pty(&mut p);
            note(&mut p, "the shell held here had ended (the host restarted, or it was closed): a new one");
            self.model.panes.insert(id, p);
        }
    }

    /// It ended: `keep`, its shell is there still (Enter goes back to it).
    fn held_ends(&mut self, id: usize, said: Option<&str>, keep: bool) {
        let Some(p) = self.model.panes.get_mut(&id) else { return };
        if let Some(s) = said {
            note(p, s);
        }
        if let Some(h) = &p.hold {
            h.ends.ended.store(true, Ordering::SeqCst);
        }
        if !keep {
            p.hold = None;
        }
    }

    /// What a host's agent says of one ("term" events).
    pub fn held_event(&mut self, host: &str, r: Value) {
        let Some(sid) = r["sid"].as_u64() else { return };
        if let (true, Some((name, kill))) = (r.get("open").is_some(), self.model.held.closing.remove(&sid)) {
            // Closed as it was being opened.
            self.request(host, Op::TermClose { sid, name, kill, idle: false }, Pending::Told);
            return;
        }
        let Some((&id, p)) = self.model.panes.iter_mut().find(|(_, p)| p.host == host && p.hold.as_ref().is_some_and(|h| h.sid == sid)) else { return };
        let Some(h) = p.hold.as_mut() else { return };
        if r.get("out").is_some() {
            let _ = h.ends.came.send((weft_core::serial_log::now(), false, decode(&r["out"])));
        } else if let Some(open) = r.get("open") {
            if h.back {
                h.drop_keys();
            }
            h.state = HeldState::Open;
            h.since = Instant::now();
            h.version = open["version"].as_str().filter(|v| !v.is_empty()).map(str::to_string);
            if open["new"] != true {
                // As it is now, not as weft last saw it.
                let (cols, rows) = weft_core::held::size(open).unwrap_or((p.term.cols, p.term.rows));
                let (cwd, guesses) = (p.term.cwd.clone().or(p.initial_cwd.clone()), self.model.settings.guess_blocks);
                let file = kept_path(&self.model.data, &h.name);
                let kept = h.kept.take().or_else(|| serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()).unwrap_or_default();
                p.start_over(cols, rows, guesses);
                p.term.cwd = cwd;
                p.term.feed(&mut p.parser, &weft_core::held::redraw(open));
                p.term.take_back(&kept, open["idle"].as_bool());
                if let Some(d) = open["cwd"].as_str().filter(|d| !d.is_empty()) {
                    p.term.set_cwd_from_process(d.to_string());
                }
                // (In the history and the records already.)
                p.hist_seen = p.term.blocks.iter().filter(|b| b.state() != BlockState::Prompt).map(|b| b.id).max().unwrap_or(0);
                p.rec_seen = p.term.blocks.iter().filter(|b| b.state() == BlockState::Done).map(|b| b.id).max().unwrap_or(0);
                p.term.replies.clear();
                p.boot_ran = true;
                p.seen = (true, true);
            }
            if let Some(h) = p.hold.as_mut() {
                h.back = true;
            }
            p.shell_pid = open["meta"]["pane_pid"].as_u64().or(p.shell_pid);
            self.model.data.log(&format!("pane {id} [{host}] {}", if open["new"] == true { "held there from now" } else { "is back" }));
            // (Its name kept, should weft end before anything else is saved.)
            self.save_settings();
        } else if let Some(why) = r["end"].as_str() {
            let (gone, opened, why) = (r["gone"] == true, r["opened"] == true, why.to_string());
            self.model.data.log(&format!("pane {id} [{host}] held terminal ended: gone {gone}, opened {opened}: {why}"));
            match (gone, opened) {
                // `exit`: ended, as any terminal's shell.
                (true, true) => {
                    if self.chosen_shell_quit(id) {
                        return;
                    }
                    if let Some(h) = self.model.panes.get(&id).and_then(|p| p.hold.as_ref()) {
                        let _ = std::fs::remove_file(kept_path(&self.model.data, &h.name));
                    }
                    self.held_ends(id, None, false)
                }
                // Its link to tmux broke (output faster than the line is:
                // "too far behind"), its shell is there: taken up again.
                (false, true) if !why.starts_with("detached") => {
                    if self.model.panes.get(&id).and_then(|p| p.hold.as_ref()).is_some_and(|h| h.since.elapsed() < Duration::from_secs(5)) {
                        self.held_ends(id, Some(&format!("its link to the shell broke ({why}); the shell goes on there: Enter goes back to it")), true);
                    } else {
                        self.held_lost(id);
                    }
                }
                (false, true) => {
                    self.held_ends(id, Some("opened in another weft: Enter brings it here"), true);
                    if let Some(h) = self.model.panes.get_mut(&id).and_then(|p| p.hold.as_mut()) {
                        h.moved = true;
                    }
                }
                // tmux would not: an ordinary one, if there was none before.
                (_, false) if !self.model.panes[&id].hold.as_ref().is_some_and(|h| h.back) => self.held_not(id, if why.is_empty() { "tmux did not start" } else { &why }),
                (_, false) => self.held_ends(id, Some(&format!("not opened: {why}")), !gone),
            }
        }
    }

    /// The shell chosen for its host ended before its prompt, nothing typed:
    /// it did not start (App::shell_failed, for a held one).
    fn chosen_shell_quit(&mut self, id: usize) -> bool {
        let Some(p) = self.model.panes.get_mut(&id) else { return false };
        catch_up(p);
        let Some(choice) = p.started_shell.clone().filter(|_| !p.seen.1 && !p.term.shell_prompted() && p.lines_sent == 0 && p.started_at.elapsed() < Self::AT_ONCE) else { return false };
        let host = p.host.clone();
        p.hold = None;
        self.shell_choice_quit(id, &host, &choice, "ended");
        true
    }

    /// A pane closed: its shell there ended too. (weft ended: left.)
    pub fn held_closed(&mut self, p: &Pane) {
        let Some(h) = &p.hold else { return };
        if h.moved || (h.state == HeldState::Waiting && !h.back) {
            return;
        }
        let _ = std::fs::remove_file(kept_path(&self.model.data, &h.name));
        if h.state == HeldState::Opening {
            self.model.held.closing.insert(h.sid, (h.name.clone(), true));
        }
        if self.model.conns.get(&p.host).is_some_and(|c| c.status == ConnStatus::Ready) {
            self.request(&p.host.clone(), Op::TermClose { sid: h.sid, name: h.name.clone(), kill: true, idle: false }, Pending::Told);
        } else {
            self.toast(format!("{} is not connected: the shell closed here goes on there", p.host), ToastKind::Info);
        }
    }

    /// Which shells a host holds, asked ("Shells…").
    pub fn list_held(&mut self, host: &str) {
        if self.can_hold(host) && self.model.conns.get(host).is_some_and(|c| c.status == ConnStatus::Ready) {
            self.request(host, Op::TermList {}, Pending::TermList);
        }
    }

    pub fn on_held_list(&mut self, host: &str, ok: bool, r: &Value, err: String) {
        let mut kept = Vec::new();
        crate::instances::closed(&self.model.data).unwrap_or_default().iter().for_each(|w| crate::instances::shells_of(&w.state, &mut kept));
        let list = match (ok, r["none"].as_str(), r["terms"].as_array()) {
            (true, None, Some(all)) => Ok(all
                .iter()
                .map(|t| {
                    let s = |k: &str| t[k].as_str().unwrap_or("").to_string();
                    HeldThere { name: s("name"), since: t["since"].as_u64().unwrap_or(0), attached: t["attached"] == true, kept: kept.contains(&(host.to_string(), s("name"))), command: s("command"), cwd: s("cwd") }
                })
                .collect()),
            (true, Some(why), _) => Err(why.to_string()),
            _ => Err(err),
        };
        self.model.held.there.insert(host.to_string(), list);
    }

    /// App's window closes: the shells its terminals have on their hosts
    /// let go of, not ended. How many.
    pub fn leave_held(&mut self) -> usize {
        let mut left = 0;
        for id in self.window_panes() {
            let Some(p) = self.model.panes.get_mut(&id) else { continue };
            let Some(h) = p.hold.as_mut().filter(|h| h.is_kept()) else { continue };
            // (Not this pane's any more: closing it does not end it.)
            h.moved = true;
            left += 1;
            let (host, sid, name) = (p.host.clone(), h.sid, h.name.clone());
            if h.state == HeldState::Opening {
                self.model.held.closing.insert(sid, (name.clone(), false));
            }
            if self.model.conns.get(&host).is_some_and(|c| c.status == ConnStatus::Ready) {
                self.request(&host, Op::TermClose { sid, name, kill: false, idle: false }, Pending::Told);
            }
        }
        left
    }

    /// The shells (host, name) the panes of weft's windows show.
    pub fn held_shown(&self) -> Vec<(String, String)> {
        self.model.panes.values().filter_map(|p| p.hold.as_ref().filter(|h| !h.moved).map(|h| (p.host.clone(), h.name.clone()))).collect()
    }

    /// Whether a pane here shows it, or waits to.
    pub fn held_here(&self, host: &str, name: &str) -> bool {
        self.model.panes.values().any(|p| p.host == host && p.hold.as_ref().is_some_and(|h| h.name == name && !h.moved))
    }

    /// One left there, in a tab of its own.
    pub fn open_held(&mut self, host: &str, name: &str) {
        let id = self.spawn_pane_as(host, None, Some(name.to_string()));
        self.show_in_new_tab(id);
    }

    /// The terminals here whose shells go on without weft.
    pub fn held_open(&self) -> Vec<usize> {
        let mut ids: Vec<usize> = self.model.panes.iter().filter(|(_, p)| p.hold.as_ref().is_some_and(|h| !h.moved && (h.back || h.state != HeldState::Waiting))).map(|(id, _)| *id).collect();
        ids.sort();
        ids
    }

    /// Close weft, and end the shells its terminals have on their hosts.
    /// Not while one cannot be reached: it would go on, unseen.
    pub fn end_held_and_quit(&mut self) {
        if self.model.held.quitting.is_none() && !self.held_host_away() {
            self.quit_ending_held();
        }
    }

    fn held_host_away(&mut self) -> bool {
        let away = |p: &Pane| self.model.conns.get(&p.host).is_none_or(|c| c.status != ConnStatus::Ready);
        let Some(host) = self.held_open().iter().map(|id| &self.model.panes[id]).find(|p| away(p)).map(|p| p.host.clone()) else { return false };
        self.toast(format!("{host} is not connected: its shells cannot be ended now. Connect again first, or close weft as usual and end them later in Shells\u{2026}"), ToastKind::Error);
        true
    }

    /// Asked and answered: ended, and weft closes once the hosts say so.
    /// `lost`: the files whose changes are to be lost, as answered.
    pub fn end_all_held(&mut self, lost: Vec<(String, String)>) {
        // (Gone while it was asked.)
        if self.model.held.quitting.is_some() || self.held_host_away() {
            return;
        }
        let ids = self.held_open();
        let mut q = Quitting { since: Instant::now(), asked: Vec::new(), done: Vec::new(), failed: Vec::new(), lost };
        for id in &ids {
            let Some(p) = self.model.panes.get_mut(id) else { continue };
            let Some(h) = p.hold.as_mut() else { continue };
            if h.state == HeldState::Opening {
                self.model.held.closing.insert(h.sid, (h.name.clone(), true));
            }
            // (Its end is not that of a tab: the tab is there again, with a
            // new shell, when weft is.)
            q.asked.push(*id);
            h.sid = 0;
            let (host, name) = (p.host.clone(), h.name.clone());
            self.request(&host, Op::TermClose { sid: 0, name, kill: true, idle: false }, Pending::HeldQuit { pane: *id });
        }
        if !ids.is_empty() {
            self.toast(format!("ending {} remote shell{}\u{2026}", ids.len(), if ids.len() == 1 { "" } else { "s" }), ToastKind::Info);
        }
        self.model.held.quitting = Some(q);
    }

    pub fn on_held_quit(&mut self, pane: usize, ok: bool, err: String) {
        let Some(q) = self.model.held.quitting.as_mut() else {
            // (Too late: weft stayed.)
            if ok {
                self.held_ends(pane, None, false);
            }
            return;
        };
        let Some(i) = q.asked.iter().position(|a| *a == pane) else { return };
        q.asked.remove(i);
        let Some(p) = self.model.panes.get_mut(&pane) else { return };
        let Some(h) = p.hold.as_mut() else { return };
        if ok {
            // (Not to be gone back to.)
            h.moved = true;
            let _ = std::fs::remove_file(kept_path(&self.model.data, &h.name));
            q.done.push(pane);
        } else {
            q.failed.push((pane, format!("{}: {}", p.host, first_line(&err))));
        }
    }

    /// Those asked to end have: weft closes. One that has not: it stays.
    fn quit_once_ended(&mut self) {
        const MOST: Duration = Duration::from_secs(8);
        let Some(q) = self.model.held.quitting.as_ref() else { return };
        if !q.asked.is_empty() && q.since.elapsed() < MOST {
            self.model.ctx.request_repaint_after(MOST.saturating_sub(q.since.elapsed()));
            return;
        }
        let Some(mut q) = self.model.held.quitting.take() else { return };
        for pane in q.asked {
            let Some(p) = self.model.panes.get(&pane) else { continue };
            q.failed.push((pane, format!("{}: no answer", p.host)));
        }
        // Changed since the question about files was answered: asked.
        let changed: Vec<_> = self.unsaved_for(&crate::confirm::Ask::EndQuit).into_iter().filter(|f| !q.lost.contains(f)).collect();
        if q.failed.is_empty() && changed.is_empty() {
            self.model.quit_confirmed = true;
            self.model.ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
            return;
        }
        for id in q.done {
            self.held_ends(id, Some("ended"), false);
        }
        if q.failed.is_empty() {
            self.ask_quit_over(changed);
        } else {
            let n = q.failed.len();
            let mut why: Vec<String> = Vec::new();
            for (id, w) in q.failed {
                // (What it did meanwhile was not taken in: as it is now.)
                self.held_let_go(id, "not ended: back to it");
                if !why.contains(&w) {
                    why.push(w);
                }
            }
            self.toast(format!("weft stays open: {n} remote shell{} not ended ({})", if n == 1 { " was" } else { "s were" }, why.join("; ")), ToastKind::Error);
        }
    }

    /// One left there, ended (`idle`: unless some weft shows it by now).
    pub fn end_held(&mut self, host: &str, name: &str, idle: bool) {
        let _ = std::fs::remove_file(kept_path(&self.model.data, name));
        self.request(host, Op::TermClose { sid: 0, name: name.to_string(), kill: true, idle }, Pending::HeldEnded);
        if let Some(Ok(all)) = self.model.held.there.get_mut(host) {
            all.retain(|t| t.name != name);
        }
    }
}

#[cfg(test)]
mod tests;
