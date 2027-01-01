//! The active theme and the semantic colour mappings the views draw with.
//! The palettes themselves live in [`super::palettes`].
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use ratatui::style::Color;

use super::custom_theme;
pub use super::palettes::*;

/// A theme the board can switch to: the built-ins, then the user's own.
struct Theme {
    name: String,
    palette: &'static Palette,
}

static THEMES: OnceLock<Vec<Theme>> = OnceLock::new();
static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn built_in() -> Vec<Theme> {
    BUILT_IN
        .iter()
        .map(|(name, palette)| Theme {
            name: name.to_string(),
            palette,
        })
        .collect()
}

fn themes() -> &'static [Theme] {
    THEMES.get_or_init(built_in)
}

/// A theme name with whitespace and the long alias of Macchiato removed.
fn canonical(name: &str) -> &str {
    match name.trim() {
        "catppuccin-macchiato" => "macchiato",
        n => n,
    }
}

/// The palette for a built-in theme name; None for an unknown name.
pub fn by_name(name: &str) -> Option<&'static Palette> {
    let name = canonical(name);
    BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, p)| *p)
}

/// A file in the plugin config directory.
fn config_path(file: &str) -> Option<PathBuf> {
    crate::config::plugin_config_dir().map(|d| d.join(file))
}

fn env_name() -> Option<String> {
    let name = std::env::var("HERDR_BEADS_THEME").ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The theme name the user chose: HERDR_BEADS_THEME, else the `theme` file in
/// the plugin config directory, the same place as the auto-dock marker. None
/// means the default.
pub fn configured_name() -> Option<String> {
    if let Some(name) = env_name() {
        return Some(name);
    }
    let name = std::fs::read_to_string(config_path("theme")?).ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// `auto`: Latte on a light terminal, Macchiato on a dark one. Asks the
/// terminal for its background colour, so it must run before the board takes
/// over the screen.
fn detect_auto() -> Result<&'static str, String> {
    use terminal_colorsaurus::{theme_mode, QueryOptions, ThemeMode};
    match theme_mode(QueryOptions::default()) {
        Ok(ThemeMode::Light) => Ok("latte"),
        Ok(ThemeMode::Dark) => Ok("macchiato"),
        Err(e) => Err(e.to_string()),
    }
}

/// Load the user's themes and choose the start-up theme. Returns a message for
/// the status line when something needs saying (an unknown name, a bad theme
/// file, a terminal that would not report its background).
pub fn init() -> Option<String> {
    let mut list = built_in();
    let mut problems = Vec::new();
    if let Some(dir) = config_path("themes") {
        let (custom, errs) = custom_theme::load_dir(&dir);
        problems = errs;
        list.extend(custom.into_iter().map(|(name, palette)| Theme {
            name,
            palette: Box::leak(Box::new(palette)),
        }));
    }
    let _ = THEMES.set(list);

    let wanted = configured_name();
    let wanted = match wanted.as_deref().map(canonical) {
        Some("auto") => detect_auto()
            .map_err(|e| problems.push(format!("theme auto: {e}; using macchiato")))
            .ok(),
        name => name,
    };
    if let Some(name) = wanted {
        match themes().iter().position(|t| t.name == name) {
            Some(i) => CURRENT.store(i, Ordering::Relaxed),
            None => problems.insert(0, format!("unknown theme {name:?}; using macchiato")),
        }
    }
    (!problems.is_empty()).then(|| problems.join(" · "))
}

fn current() -> Option<&'static Theme> {
    themes().get(CURRENT.load(Ordering::Relaxed))
}

/// The active palette (the default before [`init`]).
pub fn p() -> &'static Palette {
    current().map_or(&MACCHIATO, |t| t.palette)
}

/// The active theme's name.
pub fn name() -> &'static str {
    current().map_or("macchiato", |t| t.name.as_str())
}

/// Switch to the next theme and save the choice for the next board. Returns
/// the status line message.
pub fn cycle() -> String {
    let next = (CURRENT.load(Ordering::Relaxed) + 1) % themes().len();
    CURRENT.store(next, Ordering::Relaxed);
    let name = name();
    if env_name().is_some() {
        return format!("theme {name} (HERDR_BEADS_THEME is set, so not saved)");
    }
    let Some(path) = config_path("theme") else {
        return format!("theme {name} (not saved: no plugin config dir)");
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(&path, format!("{name}\n")) {
        Ok(()) => format!("theme {name}"),
        Err(e) => format!("theme {name} (not saved: {e})"),
    }
}

/// Column/group accent for a status.
pub fn status_color(status: &str) -> Color {
    match status {
        "open" => p().blue,
        "in_progress" => p().yellow,
        "blocked" => p().red,
        "deferred" => p().overlay1,
        "closed" => p().green,
        "pinned" => p().mauve,
        "hooked" => p().teal,
        _ => p().lavender,
    }
}

/// Priority 0..=4 color (0 = critical/red .. 4 = backlog/overlay).
pub fn priority_color(prio: u8) -> Color {
    match prio {
        0 => p().red,
        1 => p().peach,
        2 => p().yellow,
        3 => p().teal,
        _ => p().overlay0,
    }
}

pub fn priority_glyph(p: u8) -> &'static str {
    match p {
        0 => "P0",
        1 => "P1",
        2 => "P2",
        3 => "P3",
        _ => "P4",
    }
}

/// Dim agent-state hint color (idle/working/blocked/unknown), never authoritative.
pub fn agent_color(state: &str) -> Color {
    match state {
        "blocked" => p().red,
        "working" => p().blue,
        "idle" => p().green,
        _ => p().overlay0,
    }
}

/// A short 1-char tag for an issue type (`·` for a plain task).
pub fn type_glyph(t: &str) -> &'static str {
    match t {
        "bug" => "B",
        "feature" => "F",
        "epic" => "◆",
        "chore" => "C",
        "decision" => "D",
        "spike" => "S",
        "story" => "Y",
        "milestone" => "M",
        _ => "·",
    }
}

pub fn type_color(t: &str) -> Color {
    match t {
        "bug" => p().red,
        "feature" => p().green,
        "epic" => p().mauve,
        "chore" => p().overlay1,
        "decision" => p().sky,
        "spike" => p().peach,
        "story" => p().teal,
        "milestone" => p().yellow,
        _ => p().overlay0,
    }
}

/// The marker before the title of a bead blocked by another bead.
pub fn blocked_span(b: &crate::bd::types::Bead) -> Option<ratatui::text::Span<'static>> {
    b.is_blocked
        .then(|| ratatui::text::Span::styled("⛔ ", ratatui::style::Style::default().fg(p().red)))
}

/// Columns taken by `blocked_span` (the glyph is two cells wide).
pub fn blocked_width(b: &crate::bd::types::Bead) -> usize {
    if b.is_blocked {
        3
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names() {
        assert!(std::ptr::eq(by_name("macchiato").unwrap(), &MACCHIATO));
        assert!(std::ptr::eq(
            by_name(" solarized-light\n").unwrap(),
            &SOLARIZED_LIGHT
        ));
        assert!(by_name("dracula").is_none());
    }

    #[test]
    fn solarized_text_is_dark() {
        // On a light background the body text must be dark: base01.
        assert_eq!(SOLARIZED_LIGHT.text, Color::Rgb(0x58, 0x6e, 0x75));
    }
}
