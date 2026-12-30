//! When to draw on Windows: one frame for each time Windows puts the
//! desktop together, however long weft has been on.
//!
//! wgpu's usual way (Fifo) queues finished frames, each shown in its turn.
//! How many may wait is counted by Windows, and the count was seen to grow
//! over days (2 to 40): weft drew at full rate, and typing and drags were
//! shown 0.2 s and more behind the hand. So weft asks for the other way
//! (Mailbox): the newest frame is shown, the ones before it dropped,
//! nothing queues. That way holds nothing back either (700 frames a second
//! on a 100 Hz screen), so weft keeps the pace itself, here: a window
//! asked to draw (WM_PAINT) a second time before the desktop was put
//! together waits for that, and the input that came meanwhile goes first,
//! so what is drawn is where the pointer is.
//!
//! (While Windows itself moves or sizes the window, or drags files out of
//! it, its own loop runs and nothing is held back: weft then draws as often
//! as it is asked to, until the button is let go.)

use std::time::{Duration, Instant};

/// After this long since a window's last frame it draws at once.
const IDLE: Duration = Duration::from_millis(20);
/// No two frames of a window closer than this, should the wait not wait.
const LEAST: Duration = Duration::from_millis(2);
/// The class of winit's own hidden window: it asks itself to paint for every
/// event and draws nothing.
const EVENTS_CLASS: &str = "Winit Thread Event Target";

/// Which window drew when: at what turn of the desktop, and the time.
#[derive(Default)]
struct Pace {
    turn: u64,
    drawn: Vec<(isize, u64, Instant)>,
}

impl Pace {
    /// `window` is asked to draw: true, it may (and is taken to have); else
    /// it has drawn for this turn already, or a moment ago.
    fn may_draw(&mut self, window: isize, now: Instant) -> bool {
        match self.drawn.iter_mut().find(|(w, ..)| *w == window) {
            Some((_, turn, at)) => {
                let since = now.saturating_duration_since(*at);
                if since < LEAST || (*turn == self.turn && since < IDLE) {
                    return false;
                }
                (*turn, *at) = (self.turn, now);
            }
            None => {
                // (Windows closed since are let go of.)
                self.drawn.retain(|(_, _, at)| now.saturating_duration_since(*at) < Duration::from_secs(60));
                self.drawn.push((window, self.turn, now));
            }
        }
        true
    }

    /// The desktop was put together: every window may draw once more.
    fn next_turn(&mut self) {
        self.turn += 1;
    }

    /// How much longer `window` waits, its last frame too short ago.
    fn too_soon(&self, window: isize, now: Instant) -> Duration {
        self.drawn.iter().find(|(w, ..)| *w == window).map_or(Duration::ZERO, |(_, _, at)| LEAST.saturating_sub(now.saturating_duration_since(*at)))
    }
}

/// Asks Windows, on a thread of its own, when the desktop is next put
/// together: a wait that does not end (a screen off, a driver stuck) never
/// holds weft up.
struct Desktop {
    ask: std::sync::mpsc::Sender<()>,
    done: std::sync::mpsc::Receiver<()>,
    asked: bool,
}

impl Desktop {
    fn new() -> Option<Desktop> {
        let (ask, asks) = std::sync::mpsc::channel::<()>();
        let (tell, done) = std::sync::mpsc::channel();
        let run = move || {
            while asks.recv().is_ok() {
                // SAFETY: takes nothing, waits for the next composition.
                unsafe { windows_sys::Win32::Graphics::Dwm::DwmFlush() };
                if tell.send(()).is_err() {
                    return;
                }
            }
        };
        std::thread::Builder::new().name("pace".into()).spawn(run).ok()?;
        Some(Desktop { ask, done, asked: false })
    }

    /// Whether the desktop was put together since it was asked for: a turn
    /// gone by while a frame was drawn.
    fn turned(&mut self) -> bool {
        let told = self.done.try_recv().is_ok();
        if told {
            self.asked = false;
        }
        told
    }

    /// A frame is drawn now: ask for the turn after it, so that it is not
    /// missed should the frame take longer.
    fn drawing(&mut self) {
        if !self.asked {
            self.asked = self.ask.send(()).is_ok();
        }
    }

    /// Until the desktop is put together after the last frame, at most IDLE.
    fn wait(&mut self) {
        if !self.asked {
            self.asked = self.ask.send(()).is_ok();
        }
        if self.done.recv_timeout(IDLE).is_ok() {
            self.asked = false;
        }
    }
}

/// Whether `window` is winit's own for its events.
fn for_events(window: windows_sys::Win32::Foundation::HWND) -> bool {
    let mut name = [0u16; 64];
    // SAFETY: as many characters as there is room for; 0 when it is gone.
    let n = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    name[..n.max(0) as usize].iter().copied().eq(EVENTS_CLASS.encode_utf16())
}

/// The pace kept, put into the window's message loop.
pub fn keep(options: &mut eframe::NativeOptions) {
    use windows_sys::Win32::Graphics::Gdi::{RedrawWindow, RDW_INTERNALPAINT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, WM_PAINT};
    use winit::platform::windows::EventLoopBuilderExtWindows;
    let Some(mut desktop) = Desktop::new() else { return };
    let mut pace = Pace::default();
    options.event_loop_builder = Some(Box::new(move |b| {
        b.with_msg_hook(move |msg| {
            // SAFETY: winit hands the MSG it is about to dispatch.
            let msg = unsafe { &*(msg as *const MSG) };
            if msg.message != WM_PAINT || for_events(msg.hwnd) {
                return false;
            }
            if desktop.turned() {
                pace.next_turn();
            }
            let window = msg.hwnd as isize;
            if pace.may_draw(window, Instant::now()) {
                desktop.drawing();
                return false;
            }
            desktop.wait();
            std::thread::sleep(pace.too_soon(window, Instant::now()));
            pace.next_turn();
            // Asked again, behind the input that came meanwhile: Windows
            // forgets the asking once it was handed out.
            // SAFETY: the window of the message; no rectangle, no region.
            unsafe { RedrawWindow(msg.hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INTERNALPAINT) };
            true
        });
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window draws once a turn of the desktop, each window by itself,
    /// and at once after a pause, whether or not a turn was told.
    #[test]
    fn a_window_draws_once_a_turn() {
        let ms = Duration::from_millis;
        let t = Instant::now();
        let mut p = Pace::default();
        assert!(p.may_draw(1, t), "the first frame");
        assert!(!p.may_draw(1, t + ms(1)), "again in the same turn");
        assert!(p.may_draw(2, t + ms(1)), "another window");
        assert_eq!(p.too_soon(1, t + ms(1)), ms(1));
        assert_eq!(p.too_soon(1, t + ms(9)), ms(0));
        assert_eq!(p.too_soon(3, t), ms(0), "not drawn yet");
        p.next_turn();
        assert!(p.may_draw(1, t + ms(10)));
        assert!(p.may_draw(2, t + ms(10)));
        assert!(!p.may_draw(1, t + ms(12)));
        assert!(p.may_draw(1, t + ms(31)), "after a pause, no turn told");
        assert!(!p.may_draw(1, t + ms(32)));
        p.next_turn();
        assert!(!p.may_draw(1, t + ms(32)), "a turn told at once: still not closer than LEAST");
        assert!(p.may_draw(1, t + ms(33)));
        // A turn gone by while window 1 was drawn counts for it too, though
        // window 2 is the first to ask after it.
        p.next_turn();
        assert!(p.may_draw(2, t + ms(44)));
        assert!(p.may_draw(1, t + ms(45)));
    }

    /// winit's hidden window is told from the others by its class, as the
    /// winit built in names it: one is made here by making an event loop.
    #[test]
    fn winits_own_window_is_known() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetDesktopWindow, GetWindowThreadProcessId};
        use winit::platform::windows::EventLoopBuilderExtWindows;
        let _events = winit::event_loop::EventLoop::builder().with_any_thread(true).build().unwrap();
        let class: Vec<u16> = EVENTS_CLASS.encode_utf16().chain([0]).collect();
        let (mut at, mut ours) = (std::ptr::null_mut(), false);
        loop {
            // SAFETY: a class name ended by 0; the search goes on after `at`.
            at = unsafe { FindWindowExW(std::ptr::null_mut(), at, class.as_ptr(), std::ptr::null()) };
            if at.is_null() {
                break;
            }
            let mut pid = 0;
            // SAFETY: writes the process id.
            unsafe { GetWindowThreadProcessId(at, &mut pid) };
            ours |= pid == std::process::id() && for_events(at);
        }
        assert!(ours, "winit names its window otherwise now");
        // SAFETY: takes nothing.
        assert!(!for_events(unsafe { GetDesktopWindow() }));
    }

    /// Windows gone are not kept.
    #[test]
    fn windows_closed_are_let_go_of() {
        let t = Instant::now();
        let mut p = Pace::default();
        for w in 0..50 {
            assert!(p.may_draw(w, t));
        }
        assert!(p.may_draw(99, t + Duration::from_secs(61)));
        assert_eq!(p.drawn.len(), 1);
    }

    /// The wait for the desktop ends, told or not.
    #[test]
    fn the_wait_for_the_desktop_ends() {
        let mut d = Desktop::new().unwrap();
        let t = Instant::now();
        for _ in 0..10 {
            d.turned();
            d.drawing();
            d.wait();
        }
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    }
}
