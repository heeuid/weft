//! Viewing non-text files in the editor: images (png, jpg, gif, webp, bmp,
//! ico), SVG (resvg; its source is text, edited as any) and PDF (hayro,
//! pure Rust). The bytes come through the agent like any
//! file (nothing is stored on the remote side) and are rendered here.

use crate::theme;
use egui::{pos2, vec2, Color32, CornerRadius, RichText, ScrollArea, Ui};

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico"];

fn ext(path: &str) -> String {
    path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

pub fn is_image(path: &str) -> bool {
    IMAGE_EXT.contains(&ext(path).as_str())
}

pub fn is_pdf(path: &str) -> bool {
    ext(path) == "pdf"
}

/// An SVG: shown as a picture, its source a click away. (svgz: compressed,
/// a picture only.)
pub fn is_svg(path: &str) -> bool {
    matches!(ext(path).as_str(), "svg" | "svgz")
}

/// Whether a file opened to `line` is first shown rendered: markdown, and an
/// SVG unless a place in its source was asked for (a search's match, a
/// path:line).
pub fn opens_rendered(path: &str, line: usize) -> bool {
    crate::md::is_markdown(path) || (is_svg(path) && line <= 1)
}

/// How much a read may bring back: text 8 MB, images and PDFs 64 MB.
pub fn read_limit(path: &str) -> u64 {
    if is_image(path) || is_pdf(path) {
        64 * 1024 * 1024
    } else {
        8 * 1024 * 1024
    }
}

#[derive(Default)]
pub struct ImageState {
    tex: Option<egui::TextureHandle>,
    /// Original size in pixels.
    size: [usize; 2],
    error: Option<String>,
    /// None: fit the panel; Some(z): z image pixels per point.
    zoom: Option<f32>,
    /// The bytes the texture was made from (reload replaces them).
    from_len: usize,
    /// Drawn this frame (see `unload_hidden`).
    drawn: bool,
}

impl ImageState {
    #[cfg(test)]
    pub fn has_texture(&self) -> bool {
        self.tex.is_some()
    }

    /// Off the GPU unless it was drawn since the last call: an image in a
    /// tab behind another, or in a hidden editor, held its texture for as
    /// long as the tab was open. Showing it again decodes it again.
    pub fn unload_hidden(&mut self) {
        if !std::mem::take(&mut self.drawn) {
            self.tex = None;
        }
    }
}

/// GPUs cap texture sides; bigger images are shown downscaled.
const MAX_SIDE: u32 = 8192;

/// A texture for an image, a PDF page or a diagram, at full size: egui is
/// told of a smaller largest side, for its glyph atlas only (main.rs), and
/// its load_texture would object; the GPU takes these up to its own limit.
pub fn load_texture(ctx: &egui::Context, name: String, image: egui::ColorImage) -> egui::TextureHandle {
    let manager = ctx.tex_manager();
    let id = manager.write().alloc(name, image.into(), egui::TextureOptions::LINEAR);
    egui::TextureHandle::new(manager, id)
}

fn decode(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Result<(egui::TextureHandle, [usize; 2]), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let size = [img.width() as usize, img.height() as usize];
    let img = if img.width() > MAX_SIDE || img.height() > MAX_SIDE { img.thumbnail(MAX_SIDE, MAX_SIDE) } else { img };
    let rgba = img.to_rgba8();
    let color = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
    Ok((load_texture(ctx, name.to_string(), color), size))
}

/// Toolbar (fit, 1:1, zoom) and the image, centered, scrollable when larger.
pub fn image_view(ui: &mut Ui, st: &mut ImageState, path: &str, bytes: &[u8]) {
    st.drawn = true;
    if st.tex.is_none() && st.error.is_none() || st.from_len != bytes.len() {
        st.from_len = bytes.len();
        match decode(ui.ctx(), &format!("image:{path}"), bytes) {
            Ok((tex, size)) => {
                st.tex = Some(tex);
                st.size = size;
                st.error = None;
            }
            Err(e) => {
                st.tex = None;
                st.error = Some(e);
            }
        }
    }
    if let Some(e) = &st.error {
        ui.label(RichText::new(format!("can't show this image: {e}")).color(theme::error()));
        return;
    }
    let Some(tex) = st.tex.clone() else { return };
    let [w, h] = st.size;
    let avail = ui.available_size() - vec2(0.0, 30.0);
    let fit = (avail.x / w as f32).min(avail.y / h as f32).min(1.0);
    let scale = st.zoom.unwrap_or(fit);
    zoom_bar(ui, &mut st.zoom, scale, &format!("{w} \u{00d7} {h}"), bytes.len());
    picture(ui, tex.id(), vec2(w as f32, h as f32) * scale, theme::is_light());
}

/// Fit, 1:1, smaller and bigger, and what is shown at what size.
fn zoom_bar(ui: &mut Ui, zoom: &mut Option<f32>, scale: f32, size: &str, bytes: usize) {
    ui.horizontal(|ui| {
        if ui.selectable_label(zoom.is_none(), "Fit").on_hover_text("fit the panel").clicked() {
            *zoom = None;
        }
        if ui.selectable_label(*zoom == Some(1.0), "1:1").on_hover_text("actual pixels").clicked() {
            *zoom = Some(1.0);
        }
        if ui.button("\u{2212}").clicked() {
            *zoom = Some((scale / 1.25).max(0.02));
        }
        if ui.button("+").clicked() {
            *zoom = Some((scale * 1.25).min(32.0));
        }
        ui.label(RichText::new(format!("{size} \u{00b7} {:.0}% \u{00b7} {}", scale * 100.0, crate::widgets::human_size(bytes as u64))).size(11.5).color(theme::text_faint()));
    });
}

/// A picture `shown` big, centered, scrollable when larger than the room,
/// on a checkerboard (`on_light`: a light one).
fn picture(ui: &mut Ui, tex: egui::TextureId, shown: egui::Vec2, on_light: bool) {
    ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        let area = vec2(ui.available_width().max(shown.x), ui.available_height().max(shown.y));
        let (rect, _) = ui.allocate_exact_size(area, egui::Sense::hover());
        let img = egui::Rect::from_center_size(rect.center(), shown);
        // A checkerboard under transparent pixels.
        let painter = ui.painter_at(rect);
        let cell = 10.0;
        let (light, dark) = if on_light { (Color32::from_gray(245), Color32::from_gray(225)) } else { (Color32::from_gray(58), Color32::from_gray(44)) };
        painter.rect_filled(img, CornerRadius::ZERO, light);
        let visible = img.intersect(ui.clip_rect());
        let (x0, y0) = (((visible.left() - img.left()) / cell).floor() as i32, ((visible.top() - img.top()) / cell).floor() as i32);
        let (x1, y1) = (((visible.right() - img.left()) / cell).ceil() as i32, ((visible.bottom() - img.top()) / cell).ceil() as i32);
        for cy in y0.max(0)..y1 {
            for cx in x0.max(0)..x1 {
                if (cx + cy) % 2 == 1 {
                    let r = egui::Rect::from_min_size(pos2(img.left() + cx as f32 * cell, img.top() + cy as f32 * cell), vec2(cell, cell)).intersect(img);
                    painter.rect_filled(r, CornerRadius::ZERO, dark);
                }
            }
        }
        painter.image(tex, img, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    });
}

/// An SVG drawn: of which source, its own size, and the pixels at a width.
struct SvgDrawn {
    of: u64,
    result: Result<([f32; 2], egui::ColorImage), String>,
}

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
    zoom: Option<f32>,
    /// Being drawn; what came of it.
    drawing: Option<std::sync::mpsc::Receiver<SvgDrawn>>,
    drawn: bool,
}

impl SvgState {
    /// As `ImageState::unload_hidden`.
    pub fn unload_hidden(&mut self) {
        if !std::mem::take(&mut self.drawn) {
            self.tex = None;
        }
    }

    #[cfg(test)]
    pub fn pixels_wide(&self) -> Option<usize> {
        self.tex.as_ref().map(|t| t.size()[0])
    }
}

/// The most pixels an SVG is drawn at (128 MB); shown bigger, it is stretched.
const SVG_PIXELS: f32 = 32.0 * 1024.0 * 1024.0;

/// The pixels an SVG of `size` is drawn at, `want` times its size: no side
/// over what a GPU takes, not too many in all, at least one each way.
fn svg_pixels(size: [f32; 2], want: f32) -> [u32; 2] {
    let [w, h] = size;
    let scale = want.min(MAX_SIDE as f32 / w.max(h)).min((SVG_PIXELS / (w * h)).sqrt());
    size.map(|s| ((s * scale).round() as u32).clamp(1, MAX_SIDE))
}

/// An SVG's source (or svgz's bytes) at `scale` of its own size; None: as
/// big as fits `room` (never bigger than its own), by `ppp` pixels a point.
fn render_svg(source: &[u8], zoom: Option<f32>, room: egui::Vec2, ppp: f32) -> Result<([f32; 2], egui::ColorImage), String> {
    use resvg::{tiny_skia, usvg};
    // (A mark some editors put before the text: not XML.)
    let source = source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source);
    let tree = usvg::Tree::from_data(source, crate::mermaid::svg_options()).map_err(|e| e.to_string())?;
    let size = [tree.size().width(), tree.size().height()];
    let [w, h] = svg_pixels(size, zoom.unwrap_or_else(|| fit(size, room)) * ppp);
    let mut pix = tiny_skia::Pixmap::new(w, h).ok_or("too large to draw")?;
    let by = tiny_skia::Transform::from_scale(pix.width() as f32 / size[0], pix.height() as f32 / size[1]);
    resvg::render(&tree, by, &mut pix.as_mut());
    Ok((size, egui::ColorImage::from_rgba_premultiplied([pix.width() as usize, pix.height() as usize], pix.data())))
}

/// The scale at which `size` fits `room`, never bigger than it is.
fn fit(size: [f32; 2], room: egui::Vec2) -> f32 {
    (room.x / size[0]).min(room.y / size[1]).clamp(0.001, 1.0)
}

/// The SVG and its toolbar, as an image's. Its paper is a light one in any
/// theme: SVGs are drawn for a page (black where no color is said).
pub fn svg_view(ui: &mut Ui, st: &mut SvgState, path: &str, source: &[u8]) {
    st.drawn = true;
    let of = egui::util::hash(source);
    if let Some(rx) = &st.drawing {
        match rx.try_recv() {
            Ok(d) => {
                st.drawing = None;
                st.of = Some(d.of);
                match d.result {
                    Ok((size, img)) => {
                        (st.size, st.error) = (size, None);
                        st.tex = Some(load_texture(ui.ctx(), format!("svg:{path}"), img));
                    }
                    Err(e) => (st.tex, st.error) = (None, Some(e)),
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            // (The drawing itself failed.)
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                st.drawing = None;
                (st.of, st.tex, st.error) = (Some(of), None, Some("it could not be drawn".into()));
            }
        }
    }
    let room = (ui.available_size() - vec2(0.0, 30.0)).max(vec2(16.0, 16.0));
    let ppp = ui.ctx().pixels_per_point();
    let scale = st.zoom.unwrap_or_else(|| if st.tex.is_some() { fit(st.size, room) } else { 1.0 });
    let stale = match &st.tex {
        _ if st.of != Some(of) => true,
        None => st.error.is_none(),
        Some(t) => {
            // (As it will be drawn, its bounds too: one that could not be
            // had would be drawn again for ever.)
            let want = svg_pixels(st.size, scale * ppp);
            t.size().iter().zip(want).any(|(&have, want)| (have as f32 - want as f32).abs() > (want as f32 * 0.02).max(1.0))
        }
    };
    if stale && st.drawing.is_none() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (source, zoom, ctx) = (source.to_vec(), st.zoom, ui.ctx().clone());
        // (Room for a deeply nested drawing.)
        let started = std::thread::Builder::new().name("svg".into()).stack_size(16 << 20).spawn(move || {
            // (Told even if drawing panics: `tx` goes, then the repaint.)
            struct Wake(egui::Context);
            impl Drop for Wake {
                fn drop(&mut self) {
                    self.0.request_repaint();
                }
            }
            let _wake = Wake(ctx);
            let tx = tx;
            let _ = tx.send(SvgDrawn { of, result: render_svg(&source, zoom, room, ppp) });
        });
        match started {
            Ok(_) => st.drawing = Some(rx),
            Err(e) => (st.of, st.tex, st.error) = (Some(of), None, Some(e.to_string())),
        }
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

type Rendered = (usize, u32, u32, Vec<u8>);

/// A PDF being viewed: the parsed document, its page sizes, and the pages
/// rendered so far (each at the pixel width it was last needed at).
#[derive(Default)]
pub struct PdfState {
    doc: Option<std::sync::Arc<hayro::hayro_syntax::Pdf>>,
    sizes: Vec<(f32, f32)>,
    error: Option<String>,
    from_len: usize,
    pages: std::collections::HashMap<usize, (u32, egui::TextureHandle)>,
    pending: std::collections::HashSet<usize>,
    done: std::sync::Arc<std::sync::Mutex<Vec<Rendered>>>,
    /// Relative to fit-width (1.0).
    zoom: f32,
    /// Drawn this frame (see `unload_hidden`).
    drawn: bool,
}

impl PdfState {
    /// Page pictures off the GPU unless the PDF was drawn since the last
    /// call; showing it again renders the pages on screen again.
    pub fn unload_hidden(&mut self) {
        if !std::mem::take(&mut self.drawn) {
            self.pages.clear();
        }
    }
}

/// Page `i` as premultiplied RGBA on white, `width` pixels wide.
fn render_page(pdf: &hayro::hayro_syntax::Pdf, i: usize, width: u32) -> Option<(u32, u32, Vec<u8>)> {
    let page = pdf.pages().get(i)?;
    let s = width as f32 / page.render_dimensions().0.max(1.0);
    // RenderCache is not Send: one per render, on the worker thread.
    let cache = hayro::RenderCache::new();
    let px = hayro::render(
        page,
        &cache,
        &hayro::hayro_interpret::InterpreterSettings::default(),
        &hayro::RenderSettings::default(),
        &hayro::PixmapSettings { x_scale: s, y_scale: s, bg_color: hayro::vello_cpu::color::palette::css::WHITE },
    );
    Some((px.width() as u32, px.height() as u32, px.data_as_u8_slice().to_vec()))
}

/// All pages one under another; visible pages are rendered in the
/// background at the size they are shown, and again after zooming.
pub fn pdf_view(ui: &mut Ui, st: &mut PdfState, path: &str, bytes: &[u8]) {
    if st.from_len != bytes.len() || (st.doc.is_none() && st.error.is_none()) {
        *st = PdfState { from_len: bytes.len(), zoom: 1.0, ..Default::default() };
        match hayro::hayro_syntax::Pdf::new(bytes.to_vec()) {
            Ok(pdf) => {
                st.sizes = pdf.pages().iter().map(|p| p.render_dimensions()).collect();
                st.doc = Some(std::sync::Arc::new(pdf));
            }
            Err(e) => st.error = Some(format!("{e:?}")),
        }
    }
    if let Some(e) = &st.error {
        ui.label(RichText::new(format!("can't open this PDF: {e}")).color(theme::error()));
        return;
    }
    let Some(doc) = st.doc.clone() else { return };
    st.drawn = true;
    // Finished renders become textures.
    let done: Vec<Rendered> = std::mem::take(&mut *st.done.lock().unwrap());
    for (i, w, h, rgba) in done {
        st.pending.remove(&i);
        let img = egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], &rgba);
        let tex = load_texture(ui.ctx(), format!("pdf:{path}:{i}"), img);
        st.pages.insert(i, (w, tex));
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} pages", st.sizes.len())).size(12.0).color(theme::text_dim()));
        if ui.selectable_label(st.zoom == 1.0, "Fit width").clicked() {
            st.zoom = 1.0;
        }
        if ui.button("\u{2212}").clicked() {
            st.zoom = (st.zoom / 1.2).max(0.2);
        }
        if ui.button("+").clicked() {
            st.zoom = (st.zoom * 1.2).min(6.0);
        }
        ui.label(RichText::new(format!("{:.0}% \u{00b7} {}", st.zoom * 100.0, crate::widgets::human_size(bytes.len() as u64))).size(11.5).color(theme::text_faint()));
    });
    let ppp = ui.ctx().pixels_per_point();
    let fit = (ui.available_width() - 24.0).max(100.0);
    let mut wanted: Vec<(usize, u32)> = Vec::new();
    // Pages on screen, to drop the textures of the ones far from it.
    let mut shown: Option<(usize, usize)> = None;
    ScrollArea::both().id_salt(("pdf", path)).auto_shrink([false, false]).show(ui, |ui| {
        for (i, &(pw, ph)) in st.sizes.iter().enumerate() {
            let w = fit * st.zoom;
            let size = vec2(w, w * ph / pw.max(1.0));
            let row_w = ui.available_width().max(size.x + 16.0);
            let (row, _) = ui.allocate_exact_size(vec2(row_w, size.y + 22.0), egui::Sense::hover());
            let page = egui::Rect::from_min_size(pos2(row.center().x - size.x / 2.0, row.top() + 4.0), size);
            if !ui.is_rect_visible(row) {
                continue;
            }
            shown = Some(shown.map_or((i, i), |(a, _)| (a, i)));
            let p = ui.painter();
            p.rect_filled(page.translate(vec2(2.0, 2.0)), CornerRadius::same(2), Color32::from_black_alpha(60));
            p.rect_filled(page, CornerRadius::same(2), Color32::WHITE);
            let want = ((size.x * ppp).round() as u32).clamp(64, 6000);
            match st.pages.get(&i) {
                Some((have, tex)) => {
                    p.image(tex.id(), page, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    // Sharpen after zooming (the old picture stays meanwhile).
                    if (*have as f32 - want as f32).abs() / want as f32 > 0.15 {
                        wanted.push((i, want));
                    }
                }
                None => {
                    p.text(page.center(), egui::Align2::CENTER_CENTER, format!("page {}\u{2026}", i + 1), egui::FontId::proportional(13.0), Color32::from_gray(140));
                    wanted.push((i, want));
                }
            }
            p.text(pos2(row.center().x, page.bottom() + 10.0), egui::Align2::CENTER_CENTER, format!("{} / {}", i + 1, st.sizes.len()), egui::FontId::proportional(11.0), theme::text_faint());
        }
    });
    // Only pages on screen and three either side keep their picture: every
    // page scrolled past used to stay on the GPU (some MB each) for as long
    // as the PDF was open. Coming back draws them again.
    if let Some((first, last)) = shown {
        st.pages.retain(|&i, _| i + 3 >= first && i <= last + 3);
    }
    // At most two pages render at a time.
    for (i, width) in wanted {
        if st.pending.len() >= 2 || st.pending.contains(&i) {
            continue;
        }
        st.pending.insert(i);
        let (doc, done, ctx) = (doc.clone(), st.done.clone(), ui.ctx().clone());
        std::thread::spawn(move || {
            if let Some((w, h, rgba)) = render_page(&doc, i, width) {
                done.lock().unwrap().push((i, w, h, rgba));
            }
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_a_pdf_page() {
        // A one-page PDF: a black square on A4, written by hand.
        let content = b"0 0 0 rg 100 600 200 200 re f";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R >>".to_string(),
            format!("<< /Length {} >>\nstream\n{}\nendstream", content.len(), String::from_utf8_lossy(content)),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (n, o) in objs.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend(format!("{} 0 obj\n{}\nendobj\n", n + 1, o).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offsets {
            pdf.extend(format!("{o:010} 00000 n \n").as_bytes());
        }
        pdf.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        let doc = hayro::hayro_syntax::Pdf::new(pdf).expect("parse");
        assert_eq!(doc.pages().len(), 1);
        let (w, h, rgba) = render_page(&doc, 0, 595).unwrap();
        assert_eq!((w, h), (595, 842));
        let px = |x: u32, y: u32| &rgba[((y * w + x) * 4) as usize..][..4];
        assert_eq!(px(10, 10), [255, 255, 255, 255], "white background");
        assert_eq!(px(200, 842 - 700), [0, 0, 0, 255], "the square, PDF y up");
        assert!(render_page(&doc, 5, 100).is_none());
    }

    #[test]
    fn image_extensions() {
        assert!(is_image("a/b/Photo.JPG"));
        assert!(is_image("x.webp"));
        assert!(!is_image("x.rs"));
        assert!(is_svg("Logo.SVG") && is_svg("a.svgz") && !is_svg("svg") && !is_image("a.svg"));
        assert!(opens_rendered("a.svg", 0) && opens_rendered("a.svg", 1) && !opens_rendered("a.svg", 12));
        assert!(opens_rendered("a.md", 12) && !opens_rendered("a.rs", 0));
        assert!(!is_image("noext"));
        assert!(is_pdf("Report.PDF"));
        assert_eq!(read_limit("a.pdf"), 64 * 1024 * 1024);
        assert_eq!(read_limit("a.rs"), 8 * 1024 * 1024);
    }

    const ROOM: egui::Vec2 = egui::Vec2::splat(1000.0);

    fn svg(source: &str, zoom: Option<f32>) -> Result<([f32; 2], egui::ColorImage), String> {
        render_svg(source.as_bytes(), zoom, ROOM, 1.0)
    }

    /// An SVG drawn at the size asked for: sharp when bigger, smaller to fit
    /// (never bigger than its own by itself), clear where nothing is.
    #[test]
    fn draws_an_svg_at_any_size() {
        let src = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="10" height="10" fill="#f00"/></svg>"##;
        let (size, img) = svg(src, None).unwrap();
        assert_eq!((size, img.size), ([20.0, 10.0], [20, 10]));
        assert_eq!((img[(2, 5)], img[(15, 5)]), (Color32::from_rgb(255, 0, 0), Color32::TRANSPARENT));
        let (_, big) = svg(src, Some(8.0)).unwrap();
        assert_eq!(big.size, [160, 80]);
        assert_eq!((big[(79, 40)], big[(80, 40)]), (Color32::from_rgb(255, 0, 0), Color32::TRANSPARENT), "drawn again, not stretched");
        assert_eq!(render_svg(src.as_bytes(), None, vec2(10.0, 10.0), 2.0).unwrap().1.size, [20, 10], "to fit, by the screen's scale");
        // No width and height: the viewBox's. A mark before the text.
        let (size, _) = svg("\u{feff}<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 300 200'/>", None).unwrap();
        assert_eq!(size, [300.0, 200.0]);
        for bad in ["", "not an svg", "<svg", "<html/>"] {
            assert!(svg(bad, None).is_err(), "{bad:?}");
        }
    }

    /// However big an SVG says it is or is zoomed, what is drawn stays
    /// within what the GPU and memory take.
    #[test]
    fn a_huge_svg_is_drawn_within_bounds() {
        for (size, want) in [([1e6, 1e6], 1.0), ([20.0, 10.0], 1e6), ([1e7, 1.0], 1.0), ([0.001, 0.001], 1.0)] {
            let [w, h] = svg_pixels(size, want);
            assert!((1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h), "{size:?}: {w} x {h}");
            assert!(w as f32 * h as f32 <= SVG_PIXELS * 1.01, "{size:?}: {w} x {h}");
        }
        let (_, img) = svg("<svg xmlns='http://www.w3.org/2000/svg' width='10000000' height='1'/>", Some(1.0)).unwrap();
        assert_eq!(img.size, svg_pixels([1e7, 1.0], 1.0).map(|n| n as usize), "drawn as reckoned: not drawn again for ever");
    }

    /// Text in an SVG is drawn, Hangul too, whatever font it names.
    #[test]
    fn an_svg_draws_its_text() {
        for text in ["Hello", "\u{d55c}\u{ae00}"] {
            let src = format!("<svg xmlns='http://www.w3.org/2000/svg' width='100' height='40'><text x='5' y='30' font-size='24' font-family='No Such Font'>{text}</text></svg>");
            let (_, img) = svg(&src, None).unwrap();
            let inked = img.pixels.iter().filter(|p| p.a() > 128).count();
            // (A bare CI machine may have no Hangul font.)
            assert!(inked > 20 || (text != "Hello" && !cfg!(windows)), "{text}: {inked} pixels");
        }
    }

    /// An SVG that points at a file is drawn without it: one from another
    /// host must not read this PC's files or reach for a share. A picture
    /// inside it is drawn.
    #[test]
    fn an_svg_reads_no_files() {
        use base64::Engine;
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 255, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let file = std::env::temp_dir().join(format!("weft-svg-{}.png", std::process::id()));
        std::fs::write(&file, png.get_ref()).unwrap();
        let with = |href: &str| {
            let src = format!("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'><image href='{href}' width='4' height='4'/></svg>");
            svg(&src, None).unwrap().1[(2, 2)]
        };
        assert_eq!(with(&file.display().to_string()), Color32::TRANSPARENT, "a file of this PC");
        let inside = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.get_ref()));
        assert_eq!(with(&inside), Color32::from_rgb(0, 0, 255), "a picture inside it");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn decodes_the_supported_formats() {
        let img = image::RgbaImage::from_pixel(3, 2, image::Rgba([255, 0, 0, 128]));
        for fmt in [image::ImageFormat::Png, image::ImageFormat::Jpeg, image::ImageFormat::Bmp, image::ImageFormat::Gif, image::ImageFormat::WebP] {
            let mut buf = std::io::Cursor::new(Vec::new());
            let dynimg = if fmt == image::ImageFormat::Jpeg { image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(img.clone()).to_rgb8()) } else { image::DynamicImage::ImageRgba8(img.clone()) };
            dynimg.write_to(&mut buf, fmt).unwrap_or_else(|e| panic!("{fmt:?}: {e}"));
            let back = image::load_from_memory(buf.get_ref()).unwrap_or_else(|e| panic!("{fmt:?}: {e}"));
            assert_eq!((back.width(), back.height()), (3, 2), "{fmt:?}");
        }
    }
}
