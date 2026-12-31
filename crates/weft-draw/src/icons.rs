//! Vector icons painted with strokes, so they never depend on a font having
//! the right glyph (no tofu boxes, no emoji fallback surprises).

use crate::theme;
use egui::{pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Folder,
    File,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Check,
    Cross,
    Rerun,
    Copy,
    Fold,
    Unfold,
    Open,
    Plus,
    SplitRight,
    SplitDown,
    Search,
    Up,
    Refresh,
    Sidebar,
    Editor,
    Dot,
    Plug,
    Terminal,
    /// Return arrow: "go here" (cd the terminal to the browsed folder).
    EnterHere,
    Sun,
    Moon,
    /// Window-style "maximize": one square.
    Maximize,
    /// Window-style "restore down": two overlapping squares.
    Restore,
    /// A diff: a plus over a minus.
    Diff,
    /// A bar: "hide" (as JetBrains' tool windows').
    Minus,
    /// Notifications.
    Bell,
}

pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let u = s / 16.0; // design grid: 16x16
    let at = |x: f32, y: f32| pos2(c.x + (x - 8.0) * u, c.y + (y - 8.0) * u);
    let st = Stroke::new((1.4 * u).max(1.0), color);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), st));
    };
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    match icon {
        Icon::Folder => {
            let pts = vec![at(2.0, 4.0), at(6.5, 4.0), at(8.0, 5.5), at(14.0, 5.5), at(14.0, 12.5), at(2.0, 12.5)];
            p.add(Shape::convex_polygon(pts.clone(), theme::tint(color, 50), Stroke::NONE));
            p.add(Shape::closed_line(pts, st));
        }
        Icon::File => {
            let pts = vec![at(4.0, 2.0), at(9.5, 2.0), at(12.5, 5.0), at(12.5, 14.0), at(4.0, 14.0)];
            p.add(Shape::closed_line(pts, st));
            line(&[(9.5, 2.0), (9.5, 5.0), (12.5, 5.0)]);
        }
        Icon::Bell => {
            line(&[(3.0, 11.5), (4.5, 9.5), (4.5, 6.5), (5.5, 4.0), (8.0, 3.0), (10.5, 4.0), (11.5, 6.5), (11.5, 9.5), (13.0, 11.5), (3.0, 11.5)]);
            line(&[(6.5, 13.5), (9.5, 13.5)]);
        }
        Icon::ChevronRight => line(&[(6.0, 4.0), (10.0, 8.0), (6.0, 12.0)]),
        Icon::ChevronDown => line(&[(4.0, 6.0), (8.0, 10.0), (12.0, 6.0)]),
        Icon::ChevronUp => line(&[(4.0, 10.0), (8.0, 6.0), (12.0, 10.0)]),
        Icon::Up => {
            line(&[(4.0, 7.0), (8.0, 3.0), (12.0, 7.0)]);
            line(&[(8.0, 3.0), (8.0, 13.0)]);
        }
        Icon::Check => line(&[(3.0, 8.5), (6.5, 12.0), (13.0, 4.5)]),
        Icon::Cross => {
            line(&[(4.0, 4.0), (12.0, 12.0)]);
            line(&[(12.0, 4.0), (4.0, 12.0)]);
        }
        Icon::Plus => {
            line(&[(8.0, 3.0), (8.0, 13.0)]);
            line(&[(3.0, 8.0), (13.0, 8.0)]);
        }
        Icon::Minus => line(&[(3.0, 8.0), (13.0, 8.0)]),
        Icon::Rerun | Icon::Refresh => {
            let n = 14;
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = -0.6 + (i as f32 / n as f32) * 5.0;
                    at(8.0 + 5.0 * a.cos(), 8.0 + 5.0 * a.sin())
                })
                .collect();
            p.add(Shape::line(pts, st));
            let a: f32 = -0.6;
            let tip = (8.0 + 5.0 * a.cos(), 8.0 + 5.0 * a.sin());
            line(&[(tip.0 - 3.2, tip.1 - 0.4), tip, (tip.0 + 0.2, tip.1 - 3.4)]);
        }
        Icon::Copy => {
            p.rect_stroke(r(5.5, 5.5, 13.0, 13.0), CornerRadius::same(1), st, StrokeKind::Middle);
            line(&[(3.0, 10.5), (3.0, 3.0), (10.5, 3.0)]);
        }
        Icon::Fold => {
            line(&[(4.0, 3.0), (8.0, 7.0), (12.0, 3.0)]);
            line(&[(4.0, 13.0), (8.0, 9.0), (12.0, 13.0)]);
        }
        Icon::Unfold => {
            line(&[(4.0, 6.0), (8.0, 2.0), (12.0, 6.0)]);
            line(&[(4.0, 10.0), (8.0, 14.0), (12.0, 10.0)]);
        }
        Icon::Open => {
            line(&[(9.0, 3.0), (13.0, 3.0), (13.0, 7.0)]);
            line(&[(13.0, 3.0), (7.5, 8.5)]);
            line(&[(11.0, 9.5), (11.0, 13.0), (3.0, 13.0), (3.0, 5.0), (6.5, 5.0)]);
        }
        Icon::SplitRight | Icon::SplitDown => {
            p.rect_stroke(r(2.0, 3.0, 14.0, 13.0), CornerRadius::same(2), st, StrokeKind::Middle);
            match icon {
                Icon::SplitRight => line(&[(8.0, 3.0), (8.0, 13.0)]),
                _ => line(&[(2.0, 8.0), (14.0, 8.0)]),
            }
        }
        // The panel toggles show what is inside, not a side: panels can be
        // anywhere. Side panel: a file tree.
        Icon::Sidebar => {
            p.rect_stroke(r(2.0, 2.0, 7.0, 6.0), CornerRadius::same(1), st, StrokeKind::Middle);
            line(&[(4.5, 6.0), (4.5, 12.0)]);
            line(&[(4.5, 8.5), (8.0, 8.5)]);
            line(&[(4.5, 12.0), (8.0, 12.0)]);
            p.rect_stroke(r(8.0, 7.0, 14.0, 10.0), CornerRadius::same(1), st, StrokeKind::Middle);
            p.rect_stroke(r(8.0, 10.5, 14.0, 13.5), CornerRadius::same(1), st, StrokeKind::Middle);
        }
        // Editor: a page with lines of text.
        Icon::Editor => {
            line(&[(10.0, 2.0), (3.5, 2.0), (3.5, 14.0), (12.5, 14.0), (12.5, 4.5), (10.0, 2.0), (10.0, 4.5), (12.5, 4.5)]);
            line(&[(5.5, 7.0), (10.5, 7.0)]);
            line(&[(5.5, 9.5), (10.5, 9.5)]);
            line(&[(5.5, 12.0), (8.5, 12.0)]);
        }
        Icon::Search => {
            p.circle_stroke(at(7.0, 7.0), 4.0 * u, st);
            line(&[(10.0, 10.0), (13.5, 13.5)]);
        }
        Icon::Dot => {
            p.circle_filled(c, 3.2 * u, color);
        }
        Icon::Plug => {
            line(&[(6.0, 2.5), (6.0, 5.5)]);
            line(&[(10.0, 2.5), (10.0, 5.5)]);
            line(&[(4.0, 5.5), (12.0, 5.5), (12.0, 8.0), (10.0, 10.5), (6.0, 10.5), (4.0, 8.0), (4.0, 5.5)]);
            line(&[(8.0, 10.5), (8.0, 14.0)]);
        }
        Icon::Maximize => {
            p.rect_stroke(r(3.0, 3.0, 13.0, 13.0), CornerRadius::same(1), st, StrokeKind::Middle);
            line(&[(3.0, 5.0), (13.0, 5.0)]);
        }
        Icon::Diff => {
            line(&[(4.5, 5.0), (11.5, 5.0)]);
            line(&[(8.0, 1.5), (8.0, 8.5)]);
            line(&[(4.5, 12.5), (11.5, 12.5)]);
        }
        Icon::Restore => {
            p.rect_stroke(r(3.0, 6.0, 10.0, 13.0), CornerRadius::same(1), st, StrokeKind::Middle);
            line(&[(6.0, 6.0), (6.0, 3.0), (13.0, 3.0), (13.0, 10.0), (10.0, 10.0)]);
        }
        Icon::Sun => {
            p.circle_stroke(c, 3.0 * u, st);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (s, co) = a.sin_cos();
                line(&[(8.0 + 5.0 * co, 8.0 + 5.0 * s), (8.0 + 6.8 * co, 8.0 + 6.8 * s)]);
            }
        }
        Icon::Moon => {
            // Crescent: a filled disc with an offset disc in the button colour cut out.
            p.circle_filled(c, 5.5 * u, color);
            p.circle_filled(at(10.5, 5.5), 4.6 * u, crate::theme::bg_base());
        }
        Icon::EnterHere => {
            line(&[(12.5, 3.0), (12.5, 10.0), (4.0, 10.0)]);
            line(&[(6.8, 7.2), (4.0, 10.0), (6.8, 12.8)]);
        }
        Icon::Terminal => {
            p.rect_stroke(r(2.0, 3.0, 14.0, 13.0), CornerRadius::same(2), st, StrokeKind::Middle);
            line(&[(4.5, 6.0), (7.0, 8.0), (4.5, 10.0)]);
            line(&[(8.5, 10.5), (11.5, 10.5)]);
        }
    }
}

thread_local! {
    /// The icon buttons drawn since `watch` (their tips and where): an icon
    /// has no text to find it by, so the screen tests ask here. Off unless
    /// asked for: the app itself only pays the check.
    static SEEN: std::cell::RefCell<Option<Vec<(String, Rect)>>> = const { std::cell::RefCell::new(None) };
}

/// From now on, on this thread, remember each icon button drawn.
pub fn watch() {
    SEEN.with(|s| *s.borrow_mut() = Some(Vec::new()));
}

/// The icon buttons drawn since the last call (when watching).
pub fn seen() -> Vec<(String, Rect)> {
    SEEN.with(|s| s.borrow_mut().as_mut().map(std::mem::take).unwrap_or_default())
}

/// An icon button drawn by hand (a tab's ×): where it is and its tip,
/// for the UI tests (`seen`).
pub fn note(tip: &str, rect: Rect) {
    SEEN.with(|s| {
        if let Some(v) = s.borrow_mut().as_mut() {
            v.push((tip.to_string(), rect));
        }
    });
}

/// Small square icon button with hover background and a tooltip.
pub fn button(ui: &mut Ui, icon: Icon, tip: &str) -> Response {
    button_colored(ui, icon, tip, theme::text_dim())
}

pub fn button_colored(ui: &mut Ui, icon: Icon, tip: &str, color: Color32) -> Response {
    let size = vec2(22.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        // (What is seen of it: cut short by its clip.)
        note(tip, rect.intersect(ui.clip_rect()));
        let hovered = resp.hovered();
        if hovered {
            ui.painter().rect_filled(rect, CornerRadius::same(5), theme::bg_hover());
        }
        let col = if hovered { theme::text() } else { color };
        paint(ui.painter(), rect.shrink(4.0), icon, col);
    }
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

/// Icon button drawn at an absolute rect (for overlays on the terminal grid).
pub fn overlay_button(ui: &mut Ui, rect: Rect, id: egui::Id, icon: Icon, tip: &str) -> Response {
    overlay_button_styled(ui, rect, id, icon, tip, false)
}

/// Like `overlay_button`, but destructive actions (close) turn red on hover so
/// they cannot be mistaken for the buttons next to them.
pub fn overlay_button_styled(ui: &mut Ui, rect: Rect, id: egui::Id, icon: Icon, tip: &str, danger: bool) -> Response {
    let resp = ui.interact(rect, id, Sense::click());
    note(tip, rect);
    let hot = resp.hovered();
    let bg = match (hot, danger) {
        (true, true) => theme::error(),
        (true, false) => theme::bg_hover(),
        _ => theme::bg_raised(),
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    let col = match (hot, danger) {
        (true, true) => theme::bg_term(),
        (true, false) => theme::text(),
        _ => theme::text_dim(),
    };
    paint(ui.painter(), rect.shrink(3.5), icon, col);
    resp.on_hover_text(tip)
}
