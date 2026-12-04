//! Design tokens and font setup.  Every color in the UI comes from here.
//!
//! Selectable themes with one token structure: background elevation steps,
//! text levels, one accent, semantic colors and a terminal ANSI set tuned for
//! that background.  Catppuccin flavors (https://catppuccin.com, MIT) use the
//! official colors and terminal mapping; Graphite is weft's own pair.  Colors
//! are read through functions so the active theme can change at runtime.

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Vec2};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Palette {
    id: &'static str,
    name: &'static str,
    light: bool,
    bg_term: Color32,
    bg_base: Color32,
    bg_raised: Color32,
    bg_hover: Color32,
    border: Color32,
    text: Color32,
    text_dim: Color32,
    text_faint: Color32,
    accent: Color32,
    success: Color32,
    warn: Color32,
    error: Color32,
    term_fg: Color32,
    cursor: Color32,
    ansi: [Color32; 16],
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The Catppuccin colors weft uses, by their official names.
struct Flavor {
    base: u32,
    mantle: u32,
    surface0: u32,
    surface1: u32,
    surface2: u32,
    overlay0: u32,
    overlay1: u32,
    subtext0: u32,
    subtext1: u32,
    text: u32,
    rosewater: u32,
    pink: u32,
    red: u32,
    peach: u32,
    yellow: u32,
    green: u32,
    teal: u32,
    blue: u32,
}

const fn catppuccin(id: &'static str, name: &'static str, light: bool, f: Flavor) -> Palette {
    // ANSI per Catppuccin's terminal ports: black/white come from the surface
    // and subtext steps (swapped for Latte), colors are shared by normal/bright.
    let (black, white, bright_black, bright_white) =
        if light { (f.subtext1, f.surface2, f.subtext0, f.surface1) } else { (f.surface1, f.subtext1, f.surface2, f.subtext0) };
    Palette {
        id,
        name,
        light,
        bg_term: rgb(f.base),
        bg_base: rgb(f.mantle),
        bg_raised: rgb(f.surface0),
        bg_hover: rgb(f.surface1),
        border: rgb(f.surface1),
        text: rgb(f.text),
        text_dim: rgb(f.subtext0),
        text_faint: if light { rgb(f.overlay1) } else { rgb(f.overlay0) },
        accent: rgb(f.blue),
        success: rgb(f.green),
        // Latte's yellow is too faint for text on a light background.
        warn: if light { rgb(f.peach) } else { rgb(f.yellow) },
        error: rgb(f.red),
        term_fg: rgb(f.text),
        cursor: rgb(f.rosewater),
        ansi: [
            rgb(black),
            rgb(f.red),
            rgb(f.green),
            rgb(f.yellow),
            rgb(f.blue),
            rgb(f.pink),
            rgb(f.teal),
            rgb(white),
            rgb(bright_black),
            rgb(f.red),
            rgb(f.green),
            rgb(f.yellow),
            rgb(f.blue),
            rgb(f.pink),
            rgb(f.teal),
            rgb(bright_white),
        ],
    }
}

#[rustfmt::skip]
const THEMES: [Palette; 6] = [
    catppuccin("catppuccin-mocha", "Catppuccin Mocha", false, Flavor {
        base: 0x1e1e2e, mantle: 0x181825, surface0: 0x313244, surface1: 0x45475a, surface2: 0x585b70,
        overlay0: 0x6c7086, overlay1: 0x7f849c, subtext0: 0xa6adc8, subtext1: 0xbac2de, text: 0xcdd6f4,
        rosewater: 0xf5e0dc, pink: 0xf5c2e7, red: 0xf38ba8, peach: 0xfab387, yellow: 0xf9e2af,
        green: 0xa6e3a1, teal: 0x94e2d5, blue: 0x89b4fa,
    }),
    catppuccin("catppuccin-macchiato", "Catppuccin Macchiato", false, Flavor {
        base: 0x24273a, mantle: 0x1e2030, surface0: 0x363a4f, surface1: 0x494d64, surface2: 0x5b6078,
        overlay0: 0x6e738d, overlay1: 0x8087a2, subtext0: 0xa5adcb, subtext1: 0xb8c0e0, text: 0xcad3f5,
        rosewater: 0xf4dbd6, pink: 0xf5bde6, red: 0xed8796, peach: 0xf5a97f, yellow: 0xeed49f,
        green: 0xa6da95, teal: 0x8bd5ca, blue: 0x8aadf4,
    }),
    catppuccin("catppuccin-frappe", "Catppuccin Frappé", false, Flavor {
        base: 0x303446, mantle: 0x292c3c, surface0: 0x414559, surface1: 0x51576d, surface2: 0x626880,
        overlay0: 0x737994, overlay1: 0x838ba7, subtext0: 0xa5adce, subtext1: 0xb5bfe2, text: 0xc6d0f5,
        rosewater: 0xf2d5cf, pink: 0xf4b8e4, red: 0xe78284, peach: 0xef9f76, yellow: 0xe5c890,
        green: 0xa6d189, teal: 0x81c8be, blue: 0x8caaee,
    }),
    catppuccin("catppuccin-latte", "Catppuccin Latte", true, Flavor {
        base: 0xeff1f5, mantle: 0xe6e9ef, surface0: 0xccd0da, surface1: 0xbcc0cc, surface2: 0xacb0be,
        overlay0: 0x9ca0b0, overlay1: 0x8c8fa1, subtext0: 0x6c6f85, subtext1: 0x5c5f77, text: 0x4c4f69,
        rosewater: 0xdc8a78, pink: 0xea76cb, red: 0xd20f39, peach: 0xfe640b, yellow: 0xdf8e1d,
        green: 0x40a02b, teal: 0x179299, blue: 0x1e66f5,
    }),
    Palette {
        id: "graphite-dark", name: "Graphite Dark", light: false,
        bg_term: rgb(0x16181d), bg_base: rgb(0x1b1e24), bg_raised: rgb(0x23272f), bg_hover: rgb(0x2c313b), border: rgb(0x2f343e),
        text: rgb(0xd7dae0), text_dim: rgb(0x9aa1ad), text_faint: rgb(0x646b78),
        accent: rgb(0x7aa2f7), success: rgb(0x73c991), warn: rgb(0xe5c07b), error: rgb(0xf07178),
        term_fg: rgb(0xc8cdd6), cursor: rgb(0xd7dae0),
        ansi: [
            rgb(0x2a2e36), rgb(0xe06c75), rgb(0x98c379), rgb(0xe5c07b), rgb(0x61afef), rgb(0xc678dd), rgb(0x56b6c2), rgb(0xabb2bf),
            rgb(0x5c6370), rgb(0xf0878e), rgb(0xb0d791), rgb(0xf0d092), rgb(0x82c3f8), rgb(0xd694e8), rgb(0x78ced8), rgb(0xe6e9ef),
        ],
    },
    Palette {
        id: "graphite-light", name: "Graphite Light", light: true,
        bg_term: rgb(0xfbfbfc), bg_base: rgb(0xf3f4f6), bg_raised: rgb(0xffffff), bg_hover: rgb(0xe7e9ee), border: rgb(0xd5d9e0),
        text: rgb(0x1f2328), text_dim: rgb(0x555e6b), text_faint: rgb(0x8b939f),
        accent: rgb(0x2f6feb), success: rgb(0x1a7f37), warn: rgb(0x9a6700), error: rgb(0xcf222e),
        term_fg: rgb(0x24292f), cursor: rgb(0x24292f),
        ansi: [
            rgb(0x24292f), rgb(0xcf222e), rgb(0x116329), rgb(0x8a5a00), rgb(0x0969da), rgb(0x8250df), rgb(0x1b7c83), rgb(0x6e7781),
            rgb(0x57606a), rgb(0xa40e26), rgb(0x1a7f37), rgb(0x633c01), rgb(0x218bff), rgb(0xa475f9), rgb(0x3192aa), rgb(0x8c959f),
        ],
    },
];

pub const DEFAULT_DARK: &str = "catppuccin-mocha";
pub const DEFAULT_LIGHT: &str = "catppuccin-latte";

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

fn p() -> &'static Palette {
    &THEMES[ACTIVE.load(Ordering::Relaxed).min(THEMES.len() - 1)]
}

pub fn active() -> usize {
    ACTIVE.load(Ordering::Relaxed)
}

pub fn is_light() -> bool {
    p().light
}

/// (index, id, display name, is light) of every selectable theme.
pub fn themes() -> impl Iterator<Item = (usize, &'static str, &'static str, bool)> {
    THEMES.iter().enumerate().map(|(i, t)| (i, t.id, t.name, t.light))
}

/// Background, accent and text color of a theme, for pickers.
pub fn swatch(i: usize) -> [Color32; 3] {
    let t = &THEMES[i.min(THEMES.len() - 1)];
    [t.bg_term, t.accent, t.text]
}

pub fn index_of(id: &str) -> Option<usize> {
    THEMES.iter().position(|t| t.id == id)
}

/// The theme to show for a settings choice: a theme id, or "system" (the OS
/// light/dark setting picks `light` / `dark`).  "dark"/"light" from older
/// settings files map to the chosen dark/light theme.
pub fn resolve(choice: &str, dark: &str, light: &str, ctx: &egui::Context) -> usize {
    let pick = |id: &str, fallback: &str| index_of(id).or_else(|| index_of(fallback)).unwrap_or(0);
    match choice {
        "system" => {
            if ctx.system_theme() == Some(egui::Theme::Light) {
                pick(light, DEFAULT_LIGHT)
            } else {
                pick(dark, DEFAULT_DARK)
            }
        }
        "light" => pick(light, DEFAULT_LIGHT),
        "dark" => pick(dark, DEFAULT_DARK),
        id => index_of(id).unwrap_or_else(|| pick(dark, DEFAULT_DARK)),
    }
}

pub fn bg_term() -> Color32 {
    p().bg_term
}
pub fn bg_base() -> Color32 {
    p().bg_base
}
pub fn bg_raised() -> Color32 {
    p().bg_raised
}
pub fn bg_hover() -> Color32 {
    p().bg_hover
}
pub fn border() -> Color32 {
    p().border
}
pub fn text() -> Color32 {
    p().text
}
pub fn text_dim() -> Color32 {
    p().text_dim
}
pub fn text_faint() -> Color32 {
    p().text_faint
}
pub fn accent() -> Color32 {
    p().accent
}
pub fn success() -> Color32 {
    p().success
}
pub fn warn() -> Color32 {
    p().warn
}
pub fn error() -> Color32 {
    p().error
}
pub fn term_fg() -> Color32 {
    p().term_fg
}
pub fn cursor() -> Color32 {
    p().cursor
}
pub fn ansi(i: usize) -> Color32 {
    p().ansi[i & 15]
}

pub fn selection() -> Color32 {
    tint(accent(), if is_light() { 60 } else { 70 })
}

pub fn search_hit() -> Color32 {
    tint(warn(), if is_light() { 70 } else { 90 })
}

pub fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

pub fn xterm256(idx: u8) -> Color32 {
    match idx {
        0..=15 => ansi(idx as usize),
        16..=231 => {
            let i = idx - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color32::from_rgb(level(i / 36), level((i / 6) % 6), level(i % 6))
        }
        _ => {
            let v = 8 + (idx - 232) * 10;
            Color32::from_rgb(v, v, v)
        }
    }
}

pub const TERM_FONT: &str = "term";

/// Fonts built into weft: Nerd Font builds of well-known coding fonts, so
/// icons (nvim plugins, prompts, file trees) show on any machine. Their
/// licenses are next to them in fonts/.
pub const BUILTIN_FONTS: &[(&str, &str, &[u8])] = &[
    // Hangul of its own, two cells wide exactly, and the widest symbol range.
    // Not the "Mono" build: that one gives Hangul a one-cell advance while the
    // glyph is two cells wide, so it overlapped wherever text is laid out as a
    // run (editor, markdown) rather than cell by cell.
    ("builtin:d2coding", "D2Coding Nerd Font (한글)", include_bytes!("../../../fonts/D2CodingLigatureNerdFont-Regular.ttf")),
    ("builtin:jetbrains-mono", "JetBrains Mono Nerd Font", include_bytes!("../../../fonts/JetBrainsMonoNerdFontMono-Regular.ttf")),
    ("builtin:hack", "Hack Nerd Font", include_bytes!("../../../fonts/HackNerdFontMono-Regular.ttf")),
];

/// Default terminal font (settings "term_font").
pub const DEFAULT_FONT: &str = "builtin:d2coding";
/// Default for icons the terminal font lacks (settings "icon_font"): it has
/// every Nerd Font icon, where D2Coding misses a few.
pub const DEFAULT_ICON_FONT: &str = "builtin:jetbrains-mono";

/// A font setting's display name: a built-in font's name, else the file name.
pub fn font_label(spec: &str) -> String {
    if let Some(b) = BUILTIN_FONTS.iter().find(|b| b.0 == spec) {
        return b.1.to_string();
    }
    std::path::Path::new(spec).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| spec.to_string())
}

/// A font setting's data: "builtin:…" or a .ttf/.otf/.ttc path.
fn font_data(spec: &str) -> Result<FontData, String> {
    if let Some(b) = BUILTIN_FONTS.iter().find(|b| b.0 == spec) {
        return Ok(FontData::from_static(b.2));
    }
    let bytes = std::fs::read(spec).map_err(|e| format!("{spec}: {e}"))?;
    // egui panics later on data that isn't a font (or one cut short or
    // broken past its first bytes); check it now.
    if !is_font(&bytes) {
        return Err(format!("{}: not a TrueType/OpenType font", font_label(spec)));
    }
    Ok(FontData::from_owned(bytes))
}

/// Can egui use these bytes as a font (its first, in a collection)? It
/// panics on any it can't parse.
fn is_font(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && matches!(&bytes[..4], [0, 1, 0, 0] | b"OTTO" | b"ttcf" | b"true") && ttf_parser::Face::parse(bytes, 0).is_ok()
}

/// Font files a user can pick: data/fonts (fonts you downloaded) first, then
/// the system's. Bold, italic and other weights are left out; a path can
/// still be entered for those.
/// The system's font folders, on every system (those not there are
/// skipped): Windows', the user's, the X/fontconfig ones, macOS'.
fn system_font_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(w) = std::env::var("WINDIR") {
        dirs.push(format!("{w}\\Fonts").into());
    }
    if let Ok(l) = std::env::var("LOCALAPPDATA") {
        dirs.push(format!("{l}\\Microsoft\\Windows\\Fonts").into());
    }
    if let Ok(h) = std::env::var("HOME") {
        dirs.push(format!("{h}/.local/share/fonts").into());
        dirs.push(format!("{h}/.fonts").into());
        dirs.push(format!("{h}/Library/Fonts").into());
    }
    if let Ok(x) = std::env::var("XDG_DATA_DIRS") {
        dirs.extend(x.split(':').filter(|d| !d.is_empty()).map(|d| std::path::PathBuf::from(d).join("fonts")));
    }
    for d in ["/usr/share/fonts", "/usr/local/share/fonts", "/System/Library/Fonts", "/Library/Fonts"] {
        dirs.push(d.into());
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    dirs
}

/// Every font file under the system's font folders, by its file name
/// (lower case): a family is found wherever the system keeps it, in a
/// folder of its own or not (Debian's dejavu/, Fedora's
/// dejavu-sans-fonts/, Arch's TTF/: none of them written down here).
fn system_font_index() -> std::collections::HashMap<String, std::path::PathBuf> {
    font_index(system_font_dirs())
}

fn font_index(dirs: Vec<std::path::PathBuf>) -> std::collections::HashMap<String, std::path::PathBuf> {
    let mut index = std::collections::HashMap::new();
    let mut stack: Vec<(std::path::PathBuf, u8)> = dirs.into_iter().rev().map(|d| (d, 0)).collect();
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 4 {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            index.entry(e.file_name().to_string_lossy().to_lowercase()).or_insert(p);
        }
    }
    index
}

/// The file fontconfig gives for a pattern, where it is there (most
/// Linuxes, some BSDs): the system's own choice, whatever its fonts are
/// named. A family ("sans-serif"): its best match. What a font must have
/// (":lang=ko", ":charset=2800"): one that has it, or none (fc-match gives
/// its nearest even when none has it: a Korean font without Hangul, and
/// the built-in one it falls back to was not used).
fn fc_match(pattern: &str) -> Option<std::path::PathBuf> {
    if cfg!(windows) {
        return None;
    }
    let out = if pattern.starts_with(':') {
        std::process::Command::new("fc-list").args(["-f", "%{file}\n", pattern]).output().ok()?
    } else {
        std::process::Command::new("fc-match").args(["-f", "%{file}", pattern]).output().ok()?
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut files: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    files.sort();
    let p = std::path::PathBuf::from(files.first()?);
    (out.status.success() && p.is_file()).then_some(p)
}

pub fn font_files(own: &std::path::Path) -> Vec<(String, String, bool)> {
    let mut dirs: Vec<(std::path::PathBuf, bool)> = vec![(own.to_path_buf(), true)];
    dirs.extend(system_font_dirs().into_iter().map(|d| (d, false)));
    let mut out: Vec<(String, String, bool)> = Vec::new();
    // Linux keeps fonts a folder or two down.
    let mut stack: Vec<(std::path::PathBuf, bool, u8)> = dirs.into_iter().rev().map(|(d, own)| (d, own, 0)).collect();
    while let Some((d, own, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut here: Vec<(String, String, bool)> = Vec::new();
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 2 {
                    stack.push((p, own, depth + 1));
                }
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if is_regular_face(&name) {
                here.push((font_label(&name), p.display().to_string().replace('\\', "/"), own));
            }
        }
        here.sort_by_key(|f| f.0.to_lowercase());
        out.extend(here);
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|f| seen.insert(f.0.to_lowercase()));
    out
}

/// A .ttf/.otf/.ttc file that isn't a bold, italic or other non-regular face.
fn is_regular_face(file: &str) -> bool {
    let n = file.to_lowercase();
    if !(n.ends_with(".ttf") || n.ends_with(".otf") || n.ends_with(".ttc")) {
        return false;
    }
    let stem = n.rsplit_once('.').map(|s| s.0).unwrap_or(&n);
    let named = ["bold", "italic", "light", "thin", "medium", "semibold", "black", "heavy", "oblique", "condensed"].iter().any(|w| stem.contains(w));
    // Windows' short names for those faces: arialbd, consolai, seguisb, …
    let short = stem.ends_with("bd") || stem.ends_with("bi") || stem.ends_with("z") && stem.len() > 4 || stem.ends_with("sb") || stem.ends_with("sl");
    !named && !short
}

/// Font chain with explicit fallbacks so no glyph renders as tofu:
/// mono: terminal font -> Malgun Gothic (Hangul) -> icon font (Nerd Font) -> Segoe UI Symbol -> egui defaults (emoji)
/// ui:   Segoe UI -> Malgun Gothic -> icon font -> Segoe UI Symbol -> egui defaults
///
/// `term` and `icons` are font settings ("builtin:…" or a file path). One that
/// can't be read falls back to the default; the problem is returned.
pub fn install_fonts(ctx: &egui::Context, term: &str, icons: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut fonts = FontDefinitions::default();
    let mut pick = |spec: &str, fallback: &str| match font_data(spec) {
        Ok(d) => d,
        Err(e) => {
            problems.push(e);
            font_data(fallback).unwrap()
        }
    };
    let (term_data, icon_data) = (pick(term, DEFAULT_FONT), pick(icons, DEFAULT_ICON_FONT));
    // Hangul/CJK two cells wide even in fonts that say one ("Mono" builds).
    let term_data = match (term_data.index, crate::fontfix::fit_advances_to_ink(&term_data.font)) {
        (0, Some(fixed)) => FontData { font: fixed.into(), ..term_data },
        _ => term_data,
    };
    fonts.font_data.insert("mono".into(), Arc::new(term_data));
    fonts.font_data.insert("icons".into(), Arc::new(icon_data));
    // Fonts by file name, wherever the system keeps them; then what
    // fontconfig picks for the role (any font a system has, by any name).
    let index = system_font_index();
    let mut load = |key: &str, files: &[&str], fc: Option<&str>| -> Option<String> {
        let path = files.iter().find_map(|f| index.get(&f.to_lowercase()).cloned()).or_else(|| fc.and_then(fc_match))?;
        let bytes = std::fs::read(path).ok().filter(|b| is_font(b))?;
        fonts.font_data.insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
        Some(key.to_string())
    };
    let ui = load("ui", &["segoeui.ttf", "DejaVuSans.ttf"], Some("sans-serif"));
    let kr_system = load("kr", &["malgun.ttf", "NanumGothic.ttf", "NotoSansCJK-Regular.ttc", "AppleSDGothicNeo.ttc"], Some(":lang=ko"));
    // Symbols the fonts above may lack (Braille, arrows, shapes, dingbats):
    // Segoe UI Symbol; DejaVu Sans on Linux; on macOS three, none of which
    // has them all (Apple Symbols has no ✘, Zapf Dingbats no Braille).
    let sym: Vec<String> = [
        ("sym", &["seguisym.ttf", "DejaVuSans.ttf", "Apple Symbols.ttf"][..], Some(":charset=2800")),
        ("sym_dingbats", &["ZapfDingbats.ttf"][..], None),
        ("sym_braille", &["Apple Braille.ttf"][..], None),
    ]
    .into_iter()
    .filter_map(|(key, files, fc)| load(key, files, fc))
    .collect();
    let ui_bold = load("ui_bold", &["segoeuib.ttf", "DejaVuSans-Bold.ttf"], Some("sans-serif:bold"));
    let kr_bold = load("kr_bold", &["malgunbd.ttf", "NanumGothicBold.ttf", "NotoSansCJK-Bold.ttc"], None);
    // No Hangul font on the system (a Linux without Korean fonts): the one
    // built in, D2Coding, has it; else Hangul was drawn as boxes.
    let kr = kr_system.clone().or_else(|| {
        let d = font_data(DEFAULT_FONT).ok()?;
        fonts.font_data.insert("kr_builtin".into(), Arc::new(d));
        Some("kr_builtin".into())
    });

    let egui_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let egui_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let chain = |first: Option<String>, rest: &[String]| -> Vec<String> {
        let mut v: Vec<String> = first.into_iter().collect();
        v.extend(kr.clone());
        // Before Segoe UI Symbol, which has a few private-use glyphs of its own.
        v.push("icons".into());
        v.extend(sym.clone());
        for r in rest {
            if !v.contains(r) {
                v.push(r.clone());
            }
        }
        v
    };
    let term_chain = chain(Some("mono".into()), &egui_mono);
    fonts.families.insert(FontFamily::Monospace, term_chain.clone());
    fonts.families.insert(FontFamily::Name(TERM_FONT.into()), term_chain);
    // No UI font of the system's, nor a Hangul one: egui's own proportional
    // one, not the icon font (JetBrains Mono) next in the chain, which drew
    // the whole UI fixed-width on Linux.
    let first_prop = ui.or_else(|| if kr_system.is_some() { None } else { egui_prop.first().cloned() });
    let prop_chain = chain(first_prop, &egui_prop);
    // Bold family for rendered markdown: bold Latin and Hangul faces first,
    // then the regular chain so nothing renders as tofu.
    let mut bold: Vec<String> = ui_bold.into_iter().chain(kr_bold).collect();
    for f in &prop_chain {
        if !bold.contains(f) {
            bold.push(f.clone());
        }
    }
    fonts.families.insert(FontFamily::Name(crate::md::BOLD_FONT.into()), bold);
    fonts.families.insert(FontFamily::Proportional, prop_chain);
    // With the faces found for characters these lack (crate::fallback).
    crate::fallback::installed(ctx, &fonts);
    problems
}

/// Width of a terminal cell. Taken from a laid-out run, not a single glyph:
/// egui rounds each glyph's advance to whole pixels inside a run, and ASCII
/// is drawn in runs, so a single glyph's width let text drift off the grid
/// (up to more than a cell across a line: the cursor hid the last letter).
pub fn cell_width(fonts: &egui::text::Fonts, font: &FontId) -> f32 {
    const N: usize = 64;
    fonts.layout_no_wrap("M".repeat(N), font.clone(), Color32::WHITE).size().x / N as f32
}

pub fn term_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(TERM_FONT.into()))
}

/// Switch the active theme and egui's widget visuals together.
pub fn apply(ctx: &egui::Context, index: usize) {
    ACTIVE.store(index.min(THEMES.len() - 1), Ordering::Relaxed);
    let light = is_light();
    let mut style = (*ctx.style()).clone();
    use egui::TextStyle::*;
    style.text_styles.insert(Body, FontId::proportional(13.5));
    style.text_styles.insert(Button, FontId::proportional(13.0));
    style.text_styles.insert(Small, FontId::proportional(11.5));
    style.text_styles.insert(Heading, FontId::proportional(16.0));
    style.text_styles.insert(Monospace, FontId::monospace(13.0));
    style.spacing.item_spacing = Vec2::new(6.0, 4.0);
    style.spacing.button_padding = Vec2::new(8.0, 3.0);
    // A tooltip once the pointer has rested on a thing a moment, and on
    // the next thing after resting there too: egui's half second came up
    // while passing over the Files rows, and after one had come up, every
    // row passed showed its own at once (its grace time).
    style.interaction.tooltip_delay = 0.8;
    style.interaction.tooltip_grace_time = 0.0;
    style.spacing.interact_size.y = 22.0;

    let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = bg_base();
    v.window_fill = bg_raised();
    v.window_stroke = Stroke::new(1.0_f32, border());
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.extreme_bg_color = bg_term();
    v.faint_bg_color = bg_raised();
    v.code_bg_color = bg_term();
    v.override_text_color = None;
    v.hyperlink_color = accent();
    v.selection.bg_fill = tint(accent(), 55);
    v.selection.stroke = Stroke::new(1.0_f32, accent());
    v.warn_fg_color = warn();
    v.error_fg_color = error();

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = bg_base();
    w.noninteractive.weak_bg_fill = bg_base();
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, border());
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, text_dim());
    w.inactive.bg_fill = if light { bg_hover() } else { bg_raised() };
    w.inactive.weak_bg_fill = if light { bg_hover() } else { bg_raised() };
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0_f32, text());
    w.hovered.bg_fill = bg_hover();
    w.hovered.weak_bg_fill = bg_hover();
    w.hovered.bg_stroke = Stroke::new(1.0_f32, border());
    w.hovered.fg_stroke = Stroke::new(1.0_f32, text());
    w.active.bg_fill = tint(accent(), 60);
    w.active.weak_bg_fill = tint(accent(), 60);
    w.active.bg_stroke = Stroke::new(1.0_f32, accent());
    w.active.fg_stroke = Stroke::new(1.0_f32, text());
    w.open.bg_fill = bg_hover();
    w.open.weak_bg_fill = bg_hover();
    w.open.fg_stroke = Stroke::new(1.0_f32, text());
    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.corner_radius = CornerRadius::same(5);
    }
    style.visuals = v;
    // Pin egui to the palette weft chose; otherwise egui follows the OS theme
    // on its own and mixes light widgets into a dark UI (or the reverse).
    let theme = if light { egui::Theme::Light } else { egui::Theme::Dark };
    ctx.set_theme(if light { egui::ThemePreference::Light } else { egui::ThemePreference::Dark });
    ctx.set_style_of(theme, style);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that starts as a font and is not one past that (cut short,
    /// broken) is refused, instead of egui ending weft on it.
    #[test]
    fn a_broken_font_is_refused() {
        let dir = std::env::temp_dir().join(format!("weft-badfont-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("cut.ttf");
        std::fs::write(&p, [0u8, 1, 0, 0, 0, 9, 0, 0, 0xff, 0xff]).unwrap();
        let r = font_data(&p.display().to_string());
        assert!(r.is_err_and(|e| e.contains("not a TrueType/OpenType font")));
        assert!(BUILTIN_FONTS.iter().all(|b| is_font(b.2)), "the fonts weft has pass");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The UI's text is a proportional font on every system: on Linux the
    /// system's (DejaVu, in a folder of its own) was not found and the icon
    /// font, fixed-width, drew the whole UI.
    #[test]
    fn the_ui_font_is_proportional_everywhere() {
        let ctx = egui::Context::default();
        install_fonts(&ctx, DEFAULT_FONT, DEFAULT_ICON_FONT);
        let mut widths = (0.0, 0.0);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let w = |s: &str| ctx.fonts(|f| f.layout_no_wrap(s.into(), FontId::proportional(14.0), Color32::WHITE).size().x);
            widths = (w("iiiiiiii"), w("MMMMMMMM"));
        });
        assert!(widths.0 < widths.1 * 0.6, "i and M as wide: a fixed-width font drew the UI {widths:?}");
    }

    #[test]
    fn a_font_is_found_by_its_name_in_any_folder() {
        // Wherever a system keeps it (a folder of its own, two down: no
        // distribution's layout written down), first folder first.
        let root = std::env::temp_dir().join(format!("weft-fonts-{}", std::process::id()));
        let deep = root.join("a").join("some-family").join("ttf");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("WeftTest-Regular.ttf"), b"x").unwrap();
        let other = root.join("later");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("WeftTest-Regular.ttf"), b"y").unwrap();
        let index = font_index(vec![root.join("a"), other.clone()]);
        assert_eq!(index.get("wefttest-regular.ttf"), Some(&deep.join("WeftTest-Regular.ttf")), "by name, any depth, the first folder's");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn tui_symbols_never_show_as_boxes() {
        // Symbols TUIs put in key hints and status lines (gitui, lazygit,
        // btop, nvim plugins). Not every font has them all (Hack has no ␣ or
        // ⏎); the fallback chain must, whichever built-in font is chosen.
        let symbols = "␣⏎↵⇧⌘⌥⎋⌦⌫⇥⇤↑↓←→⇐⇒▲▼◀▶●○◆◇■□▪✓✔✗✘⚠…│─┼╭╮╯╰█▏▕░▒▓⣿\u{f1050}\u{e0b0}\u{f418}";
        for (spec, name, _) in BUILTIN_FONTS {
            let ctx = egui::Context::default();
            install_fonts(&ctx, spec, DEFAULT_ICON_FONT);
            let _ = ctx.run(Default::default(), |_| {});
            let missing: String = symbols.chars().filter(|c| !ctx.fonts(|f| f.has_glyph(&term_font(14.0), *c))).collect();
            assert!(missing.is_empty(), "{name}: no glyph for {missing}");
        }
    }

    #[test]
    fn text_runs_stay_on_the_cell_grid() {
        // ASCII runs are drawn as one string; their glyphs must land on the
        // columns the grid (cursor, backgrounds) uses, at any size and scale.
        let line: String = "nvim ~/.config/nvim/init.lua && cargo build --release 2>&1 | tee log.txt; ".repeat(2).chars().take(120).collect();
        for (spec, name, _) in BUILTIN_FONTS {
            for ppp in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
                let ctx = egui::Context::default();
                install_fonts(&ctx, spec, spec);
                ctx.set_pixels_per_point(ppp);
                let _ = ctx.run(Default::default(), |_| {});
                for size in [11.0f32, 13.0, 14.0, 15.0, 17.5, 20.0] {
                    let f = term_font(size);
                    let (cw, run) = ctx.fonts(|fo| (cell_width(fo, &f), fo.layout_no_wrap(line.clone(), f.clone(), Color32::WHITE).size().x));
                    let drift = run - cw * 120.0;
                    assert!(drift.abs() < 1.0, "{name} ×{ppp} {size}pt: 120 columns off by {drift:.2}px");
                }
            }
        }
    }

    #[test]
    fn hangul_takes_its_width_in_text_runs() {
        // The editor and markdown lay text out as runs: a Hangul syllable must
        // advance by its own width (two cells), or the next one overlaps it.
        for (spec, name, _) in BUILTIN_FONTS {
            let ctx = egui::Context::default();
            install_fonts(&ctx, spec, spec);
            let _ = ctx.run(Default::default(), |_| {});
            let f = FontId::monospace(14.0);
            let (cw, run) = ctx.fonts(|fo| (cell_width(fo, &f), fo.layout_no_wrap("설정파일없음".into(), f.clone(), Color32::WHITE).size().x));
            let per = run / 6.0 / cw;
            if *spec == DEFAULT_FONT {
                assert!((per - 2.0).abs() < 0.05, "{name}: Hangul advances {per:.2} cells");
            } else {
                assert!(per > 1.5, "{name}: Hangul advances {per:.2} cells");
            }
        }
    }

    #[test]
    fn builtin_fonts_have_nerd_icons() {
        let ctx = egui::Context::default();
        for (spec, name, _) in BUILTIN_FONTS {
            assert!(install_fonts(&ctx, spec, DEFAULT_ICON_FONT).is_empty());
            let _ = ctx.run(Default::default(), |_| {});
            // nvim which-key's space key, powerline arrow, folder, git branch.
            for c in ['\u{f1050}', '\u{e0b0}', '\u{f07c}', '\u{e725}', 'a', '0'] {
                assert!(ctx.fonts(|f| f.has_glyph(&term_font(14.0), c)), "{name} lacks U+{:X}", c as u32);
            }
        }
    }

    #[test]
    fn unreadable_fonts_fall_back_to_the_default() {
        let ctx = egui::Context::default();
        let junk = std::env::temp_dir().join("weft-not-a-font.ttf");
        std::fs::write(&junk, b"hello").unwrap();
        let problems = install_fonts(&ctx, &junk.display().to_string(), "C:/no/such/font.ttf");
        assert_eq!(problems.len(), 2, "{problems:?}");
        let _ = ctx.run(Default::default(), |_| {});
        assert!(ctx.fonts(|f| f.has_glyph(&term_font(14.0), '\u{f1050}')));
        let _ = std::fs::remove_file(junk);
    }

    #[test]
    fn only_regular_faces_are_offered() {
        for f in ["JetBrainsMonoNerdFont-Regular.ttf", "consola.ttf", "D2Coding.ttc", "Hack-NF.ttf", "malgun.ttf"] {
            assert!(is_regular_face(f), "{f}");
        }
        for f in ["HackNerdFont-Bold.ttf", "consolab.ttf.txt", "arialbd.ttf", "consolaz.ttf", "x-SemiLight.otf", "readme.txt"] {
            assert!(!is_regular_face(f), "{f}");
        }
        assert_eq!(font_label("builtin:hack"), "Hack Nerd Font");
        assert_eq!(font_label("C:/Fonts/My Font.ttf"), "My Font");
    }

    /// WCAG relative-luminance contrast ratio.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let ch = |v: u8| {
                let s = v as f32 / 255.0;
                if s <= 0.03928 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn themes_keep_body_text_readable() {
        for t in THEMES.iter() {
            assert!(contrast(t.text, t.bg_term) >= 6.5, "{} text {}", t.id, contrast(t.text, t.bg_term));
            assert!(contrast(t.term_fg, t.bg_term) >= 6.5, "{} term fg", t.id);
            assert!(contrast(t.text_dim, t.bg_base) >= 3.5, "{} dim text {}", t.id, contrast(t.text_dim, t.bg_base));
            // ANSI colors are each theme's own; Catppuccin Latte's yellow is
            // intentionally soft, so only rule out near-invisible ones.
            for i in (1..=6).chain(9..=14) {
                assert!(contrast(t.ansi[i], t.bg_term) >= 2.0, "{} ansi {i} {}", t.id, contrast(t.ansi[i], t.bg_term));
            }
        }
    }

    #[test]
    fn resolve_choices() {
        let ctx = egui::Context::default();
        assert_eq!(THEMES[resolve("catppuccin-frappe", DEFAULT_DARK, DEFAULT_LIGHT, &ctx)].id, "catppuccin-frappe");
        assert_eq!(THEMES[resolve("light", DEFAULT_DARK, "graphite-light", &ctx)].id, "graphite-light");
        assert_eq!(THEMES[resolve("dark", "catppuccin-macchiato", DEFAULT_LIGHT, &ctx)].id, "catppuccin-macchiato");
        assert_eq!(THEMES[resolve("no-such-theme", DEFAULT_DARK, DEFAULT_LIGHT, &ctx)].id, DEFAULT_DARK);
        assert!(index_of(DEFAULT_DARK).is_some() && index_of(DEFAULT_LIGHT).is_some());
    }
}
