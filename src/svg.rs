//! An SVG viewed in the editor (resvg). It is a program of a kind: a small
//! one can ask for any amount of memory (layers in layers, filters, a
//! compressed one's text) or time, and memory not to be had ends the whole
//! process. So it is drawn by a weft of its own (`weft --draw-svg`), with a
//! limit to both: a bad one ends that one, not the terminals.

use crate::media::{load_texture, picture, zoom_bar, MAX_SIDE};
use crate::theme;
use egui::{vec2, ColorImage, RichText, Ui, Vec2};
use std::io::{Read, Write};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The most pixels an SVG is drawn at (128 MB); shown bigger, it is stretched.
const MAX_PIXELS: f32 = 32.0 * 1024.0 * 1024.0;

/// What the drawing weft may take.
const MEMORY: usize = 1 << 30;
const SECONDS: u64 = 15;

/// Its exit codes: out of time, over its memory (where it sees that
/// itself), failed some other way. (Memory not to be had aborts it.)
const LATE: i32 = 3;
const OVER: i32 = 4;
const FAILED: i32 = 1;

/// The argument that makes a weft the drawing one. (Another version may be
/// asked, one installed while this one runs: keep both, and the format.)
pub const ARG: &str = "--draw-svg";

/// What the drawing one's answer starts with.
const MAGIC: &[u8] = b"WEFT-SVG-1\n";

/// Its own size, and the pixels.
type Picture = ([f32; 2], ColorImage);

/// No picture: why, and whether it was too much to draw (at that size),
/// not wrong in itself.
#[derive(Debug, PartialEq)]
struct Failed {
    why: String,
    too_much: bool,
}

impl From<String> for Failed {
    fn from(why: String) -> Failed {
        Failed { why, too_much: false }
    }
}

/// How to draw it: pixels to each unit of its own size, or as big as fits.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Size {
    Scale(f32),
    /// Into this many points, never bigger than its own size, by the
    /// screen's pixels to a point.
    Fit(Vec2, f32),
}

/// The scale at which `size` fits `room`, never bigger than it is.
fn fit(size: [f32; 2], room: Vec2) -> f32 {
    (room.x / size[0]).min(room.y / size[1]).clamp(0.001, 1.0)
}

/// The pixels an SVG of `size` is drawn at, `scale` times its size: no side
/// over what a GPU takes, not too many in all, at least one each way.
fn pixels(size: [f32; 2], scale: f32) -> [u32; 2] {
    let [w, h] = size;
    let scale = scale.min(MAX_SIDE as f32 / w.max(h)).min((MAX_PIXELS / (w * h)).sqrt());
    size.map(|s| ((s * scale).round() as u32).clamp(1, MAX_SIDE))
}

/// Draw an SVG's source (or svgz's bytes), here and now.
fn render(source: &[u8], at: Size) -> Result<Picture, String> {
    use resvg::{tiny_skia, usvg};
    // (A mark some editors put before the text: not XML.)
    let source = source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source);
    let tree = usvg::Tree::from_data(source, crate::mermaid::svg_options()).map_err(|e| e.to_string())?;
    let size = [tree.size().width(), tree.size().height()];
    let [w, h] = pixels(size, match at {
        Size::Scale(s) => s,
        Size::Fit(room, ppp) => fit(size, room) * ppp,
    });
    let mut pix = tiny_skia::Pixmap::new(w, h).ok_or("too large to draw")?;
    let by = tiny_skia::Transform::from_scale(w as f32 / size[0], h as f32 / size[1]);
    resvg::render(&tree, by, &mut pix.as_mut());
    Ok((size, ColorImage::from_rgba_premultiplied([w as usize, h as usize], pix.data())))
}

// ---------------------------------------------------------------------------
// The drawing weft
// ---------------------------------------------------------------------------

/// `weft --draw-svg`: how to draw it (a line) and its source on stdin, the
/// picture (or what was wrong) on stdout.
pub fn draw_and_exit() -> ! {
    // (However it hangs, or if the weft that asked is gone.)
    std::thread::spawn(|| {
        let end = Instant::now() + Duration::from_secs(SECONDS);
        while Instant::now() < end && weft_core::pty::within_memory(MEMORY) {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::process::exit(if Instant::now() < end { OVER } else { LATE });
    });
    let limited = weft_core::pty::limit_memory(MEMORY);
    // (Room for a deeply nested drawing.)
    let drawn = std::thread::Builder::new().name("svg".into()).stack_size(64 << 20).spawn(move || {
        limited.map_err(|e| format!("no limit to its memory: {e}"))?;
        let mut asked = Vec::new();
        std::io::stdin().read_to_end(&mut asked).map_err(|e| e.to_string())?;
        let (at, source) = parse_ask(&asked).ok_or("asked in a way this weft does not know")?;
        render(source, at)
    });
    let answer = match drawn.map(|t| t.join()) {
        Ok(Ok(r)) => answer(&r),
        _ => std::process::exit(FAILED),
    };
    let mut out = std::io::stdout().lock();
    let ok = out.write_all(&answer).and_then(|()| out.flush()).is_ok();
    std::process::exit(!ok as i32)
}

fn ask_line(at: Size) -> String {
    match at {
        Size::Scale(s) => format!("scale {s}\n"),
        Size::Fit(room, ppp) => format!("fit {} {} {ppp}\n", room.x, room.y),
    }
}

fn parse_ask(asked: &[u8]) -> Option<(Size, &[u8])> {
    let end = asked.iter().position(|b| *b == b'\n')?;
    let line = std::str::from_utf8(&asked[..end]).ok()?;
    let (kind, nums) = line.split_once(' ')?;
    let nums: Vec<f32> = nums.split(' ').map(|n| n.parse().ok().filter(|n: &f32| n.is_finite() && *n > 0.0)).collect::<Option<_>>()?;
    let at = match (kind, nums[..].as_ref()) {
        ("scale", [s]) => Size::Scale(*s),
        ("fit", [x, y, ppp]) => Size::Fit(vec2(*x, *y), *ppp),
        _ => return None,
    };
    Some((at, &asked[end + 1..]))
}

/// MAGIC, 1 or 0, then: its size (two f32), the pixels' (two u32), RGBA
/// premultiplied; or the error's length (u32) and text.
fn answer(r: &Result<Picture, String>) -> Vec<u8> {
    let mut v = MAGIC.to_vec();
    match r {
        Ok((size, img)) => {
            v.push(1);
            size.iter().for_each(|s| v.extend(s.to_le_bytes()));
            img.size.iter().for_each(|s| v.extend((*s as u32).to_le_bytes()));
            v.extend(img.as_raw());
        }
        Err(e) => {
            v.push(0);
            v.extend((e.len() as u32).to_le_bytes());
            v.extend(e.as_bytes());
        }
    }
    v
}

/// The answer in what the drawing one wrote; None: none (it was ended).
fn parse_answer(out: &[u8]) -> Option<Result<Picture, String>> {
    // (A test's harness says its own first.)
    let at = out.windows(MAGIC.len()).take(1024).position(|w| w == MAGIC)? + MAGIC.len();
    let (ok, rest) = out[at..].split_first()?;
    let word = |i: usize| rest.get(i * 4..i * 4 + 4).map(|b| <[u8; 4]>::try_from(b).unwrap());
    if *ok == 0 {
        let len = u32::from_le_bytes(word(0)?) as usize;
        return Some(Err(String::from_utf8_lossy(rest.get(4..4 + len)?).into_owned()));
    }
    let size = [f32::from_le_bytes(word(0)?), f32::from_le_bytes(word(1)?)];
    let [w, h] = [u32::from_le_bytes(word(2)?), u32::from_le_bytes(word(3)?)];
    if w.max(h) > MAX_SIDE || w.min(h) == 0 || !size.iter().all(|s| s.is_finite() && *s > 0.0) {
        return None;
    }
    let [w, h] = [w as usize, h as usize];
    Some(Ok((size, ColorImage::from_rgba_premultiplied([w, h], rest.get(16..16 + w * h * 4)?))))
}

// ---------------------------------------------------------------------------
// Asking it
// ---------------------------------------------------------------------------

/// The weft that draws, once started; ended when not wanted any more.
#[derive(Default)]
struct Drawer {
    child: Option<Child>,
    unwanted: bool,
}

/// A drawing under way; dropped, it is ended.
struct Drawing {
    of: u64,
    since: Instant,
    drawer: Arc<Mutex<Drawer>>,
    rx: Receiver<Result<Picture, Failed>>,
}

impl Drop for Drawing {
    fn drop(&mut self) {
        let mut d = self.drawer.lock().unwrap_or_else(|p| p.into_inner());
        d.unwanted = true;
        if let Some(c) = &mut d.child {
            // (Waited for by the thread that started it.)
            let _ = c.kill();
        }
    }
}

fn command() -> std::io::Result<std::process::Command> {
    let me = crate::host::live_exe(std::env::current_exe()?);
    let mut c = std::process::Command::new(me);
    #[cfg(not(test))]
    c.arg(ARG);
    // (The tests' own program: the test that is the drawing one.)
    #[cfg(test)]
    c.args(["svg::tests::the_drawing_weft", "--exact", "--nocapture"]).env("WEFT_SVG_CHILD", "1");
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    Ok(c)
}

/// Have it drawn by a weft of its own, and wait for it.
fn draw(source: &[u8], at: Size, drawer: &Mutex<Drawer>) -> Result<Picture, Failed> {
    let lock = || drawer.lock().unwrap_or_else(|p| p.into_inner());
    let (stdin, stdout) = {
        let mut d = lock();
        if d.unwanted {
            return Err("not wanted any more".to_string().into());
        }
        let mut child = command().and_then(|mut c| c.spawn()).map_err(|e| format!("weft could not start its drawing part: {e}"))?;
        let pipes = (child.stdin.take(), child.stdout.take());
        d.child = Some(child);
        pipes
    };
    if let Some(mut i) = stdin {
        // (Ended before it read it all: seen below.)
        let _ = i.write_all(ask_line(at).as_bytes()).and_then(|()| i.write_all(source));
    }
    let mut out = Vec::new();
    if let Some(mut o) = stdout {
        let _ = o.read_to_end(&mut out);
    }
    // (Its output closed: it has ended, or is about to.)
    let status = lock().child.as_mut().and_then(|c| c.wait().ok());
    if let Some(answer) = parse_answer(&out) {
        return answer.map_err(Failed::from);
    }
    // (An abort: what memory not to be had ends in. None: a signal's.)
    let aborted = |code: Option<i32>| code == Some(OVER) || code == Some(0xC000_0409_u32 as i32) || (cfg!(unix) && code.is_none());
    Err(match status.map(|s| s.code()) {
        Some(Some(LATE)) => Failed { why: format!("it takes more than {SECONDS} s to draw"), too_much: true },
        Some(code) if aborted(code) => Failed { why: "it takes too much memory to draw".into(), too_much: true },
        _ => "it could not be drawn".to_string().into(),
    })
}

impl Drawing {
    fn start(ctx: &egui::Context, of: u64, source: Vec<u8>, at: Size) -> std::io::Result<Drawing> {
        let (tx, rx) = std::sync::mpsc::channel();
        let drawer = Arc::new(Mutex::new(Drawer::default()));
        let (theirs, ctx) = (drawer.clone(), ctx.clone());
        std::thread::Builder::new().name("svg".into()).spawn(move || {
            let _ = tx.send(draw(&source, at, &theirs));
            ctx.request_repaint();
        })?;
        Ok(Drawing { of, since: Instant::now(), drawer, rx })
    }
}

// ---------------------------------------------------------------------------
// The view
// ---------------------------------------------------------------------------

/// An SVG being viewed: drawn in the background at the size it is shown,
/// again after zooming (sharp at any) and when its source changes.
#[derive(Default)]
pub struct SvgState {
    tex: Option<egui::TextureHandle>,
    /// Its own size (its width and height, else its viewBox's).
    size: [f32; 2],
    error: Option<String>,
    /// The source the picture (or the error) is of.
    of: Option<u64>,
    /// The biggest scale it could be drawn at, once a bigger one failed.
    most: Option<f32>,
    zoom: Option<f32>,
    drawing: Option<Drawing>,
    /// The scale it is shown at, the biggest of the panels showing it (a
    /// split editor): in the frame being drawn (its number), and before.
    shown: (u64, f32, f32),
    drawn: bool,
}

impl SvgState {
    /// Each frame, once every panel is drawn: as `ImageState::unload_hidden`
    /// (what is being drawn is ended too).
    pub fn frame_over(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.drawn) {
            self.tex = None;
            self.drawing = None;
        } else if self.shown.1 < self.shown.2 {
            // Shown smaller than the frame before: the next draws it so.
            ctx.request_repaint();
        }
    }

    /// What came of a drawing.
    fn take(&mut self, ctx: &egui::Context, path: &str, of: u64, result: Result<Picture, Failed>) {
        let same = self.of == Some(of);
        if (!same || self.tex.is_none()) && self.zoom.is_some() && matches!(&result, Err(f) if f.too_much) {
            // Changed or hidden while zoomed in, and too much at that zoom:
            // to fit.
            (self.zoom, self.shown) = (None, Default::default());
            return;
        }
        self.of = Some(of);
        match (result, &self.tex) {
            (Ok((size, img)), _) => {
                (self.size, self.error) = (size, None);
                self.tex = Some(load_texture(ctx, format!("svg:{path}"), img));
            }
            // Drawn before, not this big: as big as it was, stretched.
            // (By its longer side: rounded to pixels the least.)
            (Err(_), Some(t)) if same => {
                let long = (self.size[1] > self.size[0]) as usize;
                self.most = Some(t.size()[long] as f32 / self.size[long]);
            }
            (Err(f), _) => (self.tex, self.error) = (None, Some(f.why)),
        }
        if !same {
            self.most = None;
        }
    }

    #[cfg(test)]
    pub fn pixels_wide(&self) -> Option<usize> {
        self.tex.as_ref().map(|t| t.size()[0])
    }

    #[cfg(test)]
    pub fn drawing(&self) -> bool {
        self.drawing.is_some()
    }
}

/// The SVG and its toolbar, as an image's. Its paper is a light one in any
/// theme: SVGs are drawn for a page (black where no color is said).
pub fn svg_view(ui: &mut Ui, st: &mut SvgState, path: &str, source: &[u8]) {
    st.drawn = true;
    let of = egui::util::hash(source);
    if let Some(d) = &st.drawing {
        let came = match d.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("it could not be drawn".to_string().into())),
        };
        if let Some(r) = came {
            let of = d.of;
            st.drawing = None;
            st.take(ui.ctx(), path, of, r);
        }
    }
    let room = (ui.available_size() - vec2(0.0, 30.0)).max(vec2(16.0, 16.0));
    let ppp = ui.ctx().pixels_per_point();
    let known = st.size[0] > 0.0;
    let scale = st.zoom.unwrap_or_else(|| if known { fit(st.size, room) } else { 1.0 });
    let pass = ui.ctx().cumulative_pass_nr();
    if st.shown.0 != pass {
        st.shown = (pass, 0.0, st.shown.1);
    }
    st.shown.1 = st.shown.1.max(scale * ppp);
    let want = st.shown.1.max(st.shown.2).min(st.most.unwrap_or(f32::MAX));
    let changed = st.of != Some(of);
    let stale = match &st.tex {
        _ if changed => true,
        None => st.error.is_none(),
        // (As it will be drawn, its bounds too: one that could not be had
        // would be drawn again for ever.)
        Some(t) => t.size().iter().zip(pixels(st.size, want)).any(|(&have, want)| (have as f32 - want as f32).abs() > (want as f32 * 0.02).max(1.0)),
    };
    // One at a time; a slow one of a source changed since is ended.
    if st.drawing.as_ref().is_some_and(|d| d.of != of && d.since.elapsed() > Duration::from_secs(1)) {
        st.drawing = None;
    }
    if stale && st.drawing.is_none() {
        let at = match st.zoom {
            Some(z) if changed => Size::Scale(z * ppp),
            None if changed || !known => Size::Fit(room, ppp),
            _ => Size::Scale(want),
        };
        match Drawing::start(ui.ctx(), of, source.to_vec(), at) {
            Ok(d) => st.drawing = Some(d),
            Err(e) => st.take(ui.ctx(), path, of, Err(e.to_string().into())),
        }
    }
    if let Some(d) = st.drawing.as_ref().filter(|d| d.of != of) {
        // (To end it then, if nothing else draws a frame.)
        ui.ctx().request_repaint_after(Duration::from_millis(1050).saturating_sub(d.since.elapsed()));
    }
    if let Some(e) = &st.error {
        ui.label(RichText::new(format!("can't show this image: {e}")).color(theme::error()));
        return;
    }
    let Some(tex) = st.tex.clone() else {
        ui.spinner();
        return;
    };
    let [w, h] = st.size;
    let side = |s: f32| format!("{}", (s * 10.0).round() / 10.0);
    zoom_bar(ui, &mut st.zoom, scale, &format!("{} \u{00d7} {}", side(w), side(h)), source.len());
    picture(ui, tex.id(), vec2(w, h) * scale, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Color32;

    /// Not a test when `command` starts it: the drawing weft.
    #[test]
    fn the_drawing_weft() {
        if std::env::var_os("WEFT_SVG_CHILD").is_some() {
            draw_and_exit();
        }
    }

    const ROOM: Size = Size::Fit(Vec2::splat(1000.0), 1.0);

    fn svg(source: &str, at: Size) -> Result<Picture, String> {
        render(source.as_bytes(), at)
    }

    /// An SVG drawn at the size asked for: sharp when bigger, smaller to fit
    /// (never bigger than its own by itself), clear where nothing is.
    #[test]
    fn draws_at_any_size() {
        let src = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="10" height="10" fill="#f00"/></svg>"##;
        let (size, img) = svg(src, ROOM).unwrap();
        assert_eq!((size, img.size), ([20.0, 10.0], [20, 10]));
        assert_eq!((img[(2, 5)], img[(15, 5)]), (Color32::from_rgb(255, 0, 0), Color32::TRANSPARENT));
        let (_, big) = svg(src, Size::Scale(8.0)).unwrap();
        assert_eq!(big.size, [160, 80]);
        assert_eq!((big[(79, 40)], big[(80, 40)]), (Color32::from_rgb(255, 0, 0), Color32::TRANSPARENT), "drawn again, not stretched");
        assert_eq!(svg(src, Size::Fit(vec2(10.0, 10.0), 2.0)).unwrap().1.size, [20, 10], "to fit, by the screen's scale");
        // No width and height: the viewBox's. A mark before the text.
        let (size, _) = svg("\u{feff}<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 300 200'/>", ROOM).unwrap();
        assert_eq!(size, [300.0, 200.0]);
        for bad in ["", "not an svg", "<svg", "<html/>"] {
            assert!(svg(bad, ROOM).is_err(), "{bad:?}");
        }
    }

    /// However big an SVG says it is or is zoomed, what is drawn stays
    /// within what the GPU and memory take.
    #[test]
    fn a_huge_one_is_drawn_within_bounds() {
        for (size, want) in [([1e6, 1e6], 1.0), ([20.0, 10.0], 1e6), ([1e7, 1.0], 1.0), ([0.001, 0.001], 1.0)] {
            let [w, h] = pixels(size, want);
            assert!((1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h), "{size:?}: {w} x {h}");
            assert!(w as f32 * h as f32 <= MAX_PIXELS * 1.01, "{size:?}: {w} x {h}");
        }
        let (_, img) = svg("<svg xmlns='http://www.w3.org/2000/svg' width='10000000' height='1'/>", Size::Scale(1.0)).unwrap();
        assert_eq!(img.size, pixels([1e7, 1.0], 1.0).map(|n| n as usize), "drawn as reckoned: not drawn again for ever");
    }

    /// Text in an SVG is drawn, Hangul too, whatever font it names.
    #[test]
    fn draws_its_text() {
        for text in ["Hello", "\u{d55c}\u{ae00}"] {
            let src = format!("<svg xmlns='http://www.w3.org/2000/svg' width='100' height='40'><text x='5' y='30' font-size='24' font-family='No Such Font'>{text}</text></svg>");
            let (_, img) = svg(&src, ROOM).unwrap();
            let inked = img.pixels.iter().filter(|p| p.a() > 128).count();
            // (A bare CI machine may have no Hangul font.)
            assert!(inked > 20 || (text != "Hello" && !cfg!(windows)), "{text}: {inked} pixels");
        }
    }

    /// An SVG that points at a file is drawn without it: one from another
    /// host must not read this PC's files or reach for a share. A picture
    /// inside it is drawn.
    #[test]
    fn reads_no_files() {
        use base64::Engine;
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 255, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let file = std::env::temp_dir().join(format!("weft-svg-{}.png", std::process::id()));
        std::fs::write(&file, png.get_ref()).unwrap();
        let with = |href: &str| {
            let src = format!("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'><image href='{href}' width='4' height='4'/></svg>");
            svg(&src, ROOM).unwrap().1[(2, 2)]
        };
        assert_eq!(with(&file.display().to_string()), Color32::TRANSPARENT, "a file of this PC");
        let inside = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.get_ref()));
        assert_eq!(with(&inside), Color32::from_rgb(0, 0, 255), "a picture inside it");
        let _ = std::fs::remove_file(&file);
    }

    /// What is asked of the drawing weft and what it answers, read back; cut
    /// short or nonsense, none.
    #[test]
    fn asked_and_answered() {
        for at in [Size::Scale(1.25), Size::Fit(vec2(640.5, 480.0), 1.5)] {
            let mut asked = ask_line(at).into_bytes();
            asked.extend(b"<svg/>\nmore");
            assert_eq!(parse_ask(&asked), Some((at, &b"<svg/>\nmore"[..])));
        }
        for bad in ["", "scale 1", "scale NaN\n", "scale -1\n", "fit 1 2\n", "what 1\n"] {
            assert_eq!(parse_ask(bad.as_bytes()), None, "{bad:?}");
        }
        let pic = ([2.0, 1.0], ColorImage::new([2, 1], Color32::RED));
        let v = answer(&Ok(pic.clone()));
        let (size, img) = parse_answer(&[b"running 1 test\n".to_vec(), v.clone()].concat()).unwrap().unwrap();
        assert_eq!((size, img.pixels), (pic.0, pic.1.pixels));
        assert!(parse_answer(&v[..v.len() - 1]).is_none(), "cut short");
        assert_eq!(parse_answer(&answer(&Err("no".into()))).unwrap().unwrap_err(), "no");
        assert!(parse_answer(b"").is_none() && parse_answer(b"test failed").is_none());
    }

    /// Drawn by a weft of its own: one that asks for more memory than there
    /// is (layers in layers; a small svgz of a huge text) ends that one and
    /// says so; this one goes on.
    #[test]
    fn a_hostile_one_ends_only_its_drawing() {
        let one = |source: &[u8], at: Size| draw(source, at, &Mutex::default());
        let (size, img) = one(b"<svg xmlns='http://www.w3.org/2000/svg' width='30' height='20'/>", ROOM).unwrap();
        assert_eq!((size, img.size), ([30.0, 20.0], [30, 20]));
        let e = one(b"<svg", ROOM).unwrap_err();
        assert!(!e.too_much && !e.why.contains("memory"), "only broken, in its own words: {e:?}");
        let deep = 300;
        let layers = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='5000' height='5000'>{}<rect width='5000' height='5000'/><rect width='9' height='9'/>{}</svg>",
            "<g opacity='.9'><rect width='5000' height='5000'/>".repeat(deep),
            "</g>".repeat(deep)
        );
        let e = one(layers.as_bytes(), Size::Scale(1.0)).unwrap_err();
        assert!(e.too_much, "layers: {e:?}");
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let spaces = vec![b' '; 16 << 20];
        for _ in 0..200 {
            gz.write_all(&spaces).unwrap();
        }
        // (Refused in either way: its text not to be had, or the weft ended.)
        assert!(one(&gz.finish().unwrap(), ROOM).is_err(), "a bomb");
    }

    /// Too much to draw as zoomed in: the picture there was stays, as big as
    /// it could be (a long narrow one too); changed meanwhile, back to fit.
    #[test]
    fn too_much_at_a_zoom_keeps_a_picture() {
        let ctx = egui::Context::default();
        let too_much = || Err(Failed { why: "too much".into(), too_much: true });
        let mut st = SvgState::default();
        st.take(&ctx, "a", 1, Ok(([10.0, 5000.0], ColorImage::new([2, 800], Color32::RED))));
        st.zoom = Some(8.0);
        st.take(&ctx, "a", 1, too_much());
        assert!(st.error.is_none() && st.tex.is_some());
        assert_eq!(pixels(st.size, st.most.unwrap()), [2, 800], "what it has: not asked for again");
        st.take(&ctx, "a", 2, too_much());
        assert_eq!((st.zoom, st.error.as_deref(), st.of), (None, None, Some(1)), "to fit, asked for again");
        st.take(&ctx, "a", 2, too_much());
        assert!(st.error.is_some(), "not even so: said");
        // Hidden (its picture let go) as it was drawn too big: to fit too.
        let mut st = SvgState { of: Some(1), size: [10.0, 10.0], zoom: Some(8.0), shown: (1, 80.0, 80.0), ..Default::default() };
        st.take(&ctx, "a", 1, too_much());
        assert_eq!((st.zoom, st.error.as_deref(), st.shown), (None, None, (0, 0.0, 0.0)));
    }

    /// Not wanted any more (its tab closed, its source changed), the drawing
    /// weft is ended, started or not.
    #[test]
    fn an_unwanted_drawing_is_ended() {
        let blurs = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='4000' height='4000'><filter id='f'>{}</filter><rect width='4000' height='4000' filter='url(#f)'/></svg>",
            "<feTurbulence baseFrequency='.1' numOctaves='9'/>".repeat(40)
        );
        let d = Drawing::start(&egui::Context::default(), 1, blurs.into_bytes(), Size::Scale(1.0)).unwrap();
        let drawer = d.drawer.clone();
        let until = Instant::now() + Duration::from_secs(10);
        while drawer.lock().unwrap().child.is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(300));
        assert!(d.rx.try_recv().is_err(), "a slow one");
        let since = Instant::now();
        drop(d);
        while !matches!(drawer.lock().unwrap().child.as_mut().unwrap().try_wait(), Ok(Some(_))) {
            assert!(since.elapsed() < Duration::from_secs(5), "still drawing");
            std::thread::sleep(Duration::from_millis(10));
        }
        let unwanted = Mutex::new(Drawer { child: None, unwanted: true });
        assert!(draw(b"<svg/>", ROOM, &unwanted).is_err() && unwanted.lock().unwrap().child.is_none(), "not started");
    }
}
