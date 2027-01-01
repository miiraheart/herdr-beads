//! User themes: one file per theme in the `themes` folder of the plugin config
//! directory. The file name is the theme name. Each line sets one colour:
//!
//! ```text
//! # start from a built-in theme, then change what you like
//! inherit = latte
//! red = #d20f39
//! ```

use std::path::Path;

use ratatui::style::Color;

use super::palettes::{Palette, BUILT_IN, MACCHIATO};

/// Every theme in `dir`, sorted by name, plus one message per problem found.
/// A theme with a bad line still loads; only that line is skipped.
pub fn load_dir(dir: &Path) -> (Vec<(String, Palette)>, Vec<String>) {
    let mut themes = Vec::new();
    let mut problems = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (themes, problems);
    };
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    paths.sort();
    for path in paths {
        let Some(name) = path.file_stem().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if BUILT_IN.iter().any(|(n, _)| *n == name) || name == "auto" {
            problems.push(format!("theme {name:?}: name taken by a built-in theme"));
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let (palette, errs) = parse(&text);
                problems.extend(errs.into_iter().map(|e| format!("theme {name:?}: {e}")));
                themes.push((name.to_string(), palette));
            }
            Err(e) => problems.push(format!("theme {name:?}: {e}")),
        }
    }
    (themes, problems)
}

/// A palette from a theme file. `inherit` may appear anywhere; the colours
/// set in the file win over the inherited ones.
pub fn parse(text: &str) -> (Palette, Vec<String>) {
    let mut problems = Vec::new();
    let mut lines = Vec::new();
    let mut palette = MACCHIATO;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            problems.push(format!("line {}: expected name = value", i + 1));
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key == "inherit" {
            match BUILT_IN.iter().find(|(n, _)| *n == value) {
                Some((_, base)) => palette = **base,
                None => problems.push(format!("line {}: unknown theme {value:?}", i + 1)),
            }
        } else {
            lines.push((i + 1, key, value));
        }
    }
    for (n, key, value) in lines {
        let Some(slot) = field_mut(&mut palette, key) else {
            problems.push(format!("line {n}: unknown colour {key:?}"));
            continue;
        };
        match hex(value) {
            Some(color) => *slot = color,
            None => problems.push(format!("line {n}: {value:?} is not #rrggbb")),
        }
    }
    (palette, problems)
}

fn hex(value: &str) -> Option<Color> {
    let digits = value.strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some(Color::Rgb(byte(0)?, byte(2)?, byte(4)?))
}

fn field_mut<'a>(p: &'a mut Palette, key: &str) -> Option<&'a mut Color> {
    Some(match key {
        "base" => &mut p.base,
        "mantle" => &mut p.mantle,
        "surface0" => &mut p.surface0,
        "surface1" => &mut p.surface1,
        "surface2" => &mut p.surface2,
        "overlay0" => &mut p.overlay0,
        "overlay1" => &mut p.overlay1,
        "text" => &mut p.text,
        "subtext" => &mut p.subtext,
        "rosewater" => &mut p.rosewater,
        "red" => &mut p.red,
        "maroon" => &mut p.maroon,
        "peach" => &mut p.peach,
        "yellow" => &mut p.yellow,
        "green" => &mut p.green,
        "teal" => &mut p.teal,
        "sky" => &mut p.sky,
        "blue" => &mut p.blue,
        "lavender" => &mut p.lavender,
        "mauve" => &mut p.mauve,
        "flamingo" => &mut p.flamingo,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::palettes::LATTE;

    #[test]
    fn inherit_then_override() {
        let (p, problems) = parse("# mine\nred = #ff0000\ninherit = latte\n");
        assert!(problems.is_empty());
        assert_eq!(p.red, Color::Rgb(0xff, 0, 0));
        assert_eq!(p.text, LATTE.text);
    }

    #[test]
    fn bad_lines_are_reported_and_skipped() {
        let (p, problems) = parse("red = ff0000\npink = #ffffff\nblue\ninherit = nope\n");
        assert_eq!(p, MACCHIATO);
        assert_eq!(problems.len(), 4);
        assert!(problems[0].starts_with("line 3"));
    }
}
