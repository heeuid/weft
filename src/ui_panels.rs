//! Chrome around the terminals, one file each: commands and keys
//! (`commands`), the tab bar, the status bar, the panels' layout, the side
//! panel's tabs (`side/*`), the editor (`editor_ui`), the palette and
//! connect box, weft's own windows and menus (`dialogs/*`). What they share
//! is here (docs/architecture.md 0.7, step 5).

mod commands;
mod strip;
mod tabbar;
mod status;
mod layout;
mod panel_state;
mod side;
mod editor_ui;
mod palette;
mod dialogs;

use self::commands::*;
use self::side::SIDE_TABS;
use crate::tools::Tool;
use self::strip::{ListGroup, ListPick, ListRow, Mark, MenuAt, StripAct, StripOpts, StripTab};
pub(crate) use self::commands::{key_to_app, Cmd};
pub(crate) use self::strip::tab_drop_index;
pub(crate) use self::editor_ui::TabKind;
#[cfg(test)]
pub(crate) use self::editor_ui::{editor_layouts, kept_galleys};

use crate::app::*;
use crate::find::{self, MatchMode};
use crate::editfind;
use crate::highlight;
use crate::md;
use crate::host::{ConnStatus, HostKind};
use crate::icons::{self, Icon};
use crate::term::BlockState;
use crate::theme;
use crate::ui_term::{fmt_dur, take_key, visual_rows, VRow};
use crate::widgets::{human_size, text_fit, text_width};
use egui::text::LayoutJob;
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Id, Key, Layout, Modifiers, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

pub fn host_color(host: &str) -> Color32 {
    if host == "local" {
        return theme::text_dim();
    }
    let palette = [theme::accent(), theme::ansi(6), theme::ansi(5), theme::ansi(3), theme::ansi(2), theme::ansi(9)];
    let h = host.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    palette[(h as usize) % palette.len()]
}

/// A mouse press this frame that started outside `rect` (closes popups).
/// A press released in the same frame is ignored: that is the click that
/// opened the popup (e.g. the toolbar button), not a click away from it.
fn clicked_outside(ctx: &egui::Context, rect: egui::Rect) -> bool {
    ctx.input(|i| {
        i.pointer.any_pressed() && !i.pointer.any_released() && i.pointer.press_origin().map(|p| !rect.contains(p)).unwrap_or(false)
    })
}

