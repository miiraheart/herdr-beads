use std::path::{Path, PathBuf};

fn config_path() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(path) = var("HERDR_CONFIG_PATH") {
        return Some(PathBuf::from(path));
    }
    let base = var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|home| Path::new(&home).join(".config")))?;
    Some(base.join("herdr").join("config.toml"))
}

fn parse_mouse_capture(text: &str) -> Option<bool> {
    let config: toml::Table = text.parse().ok()?;
    config.get("ui")?.get("mouse_capture")?.as_bool()
}

pub fn mouse_capture() -> bool {
    config_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| parse_mouse_capture(&text))
        .unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::parse_mouse_capture;

    #[test]
    fn reads_the_ui_setting() {
        assert_eq!(
            parse_mouse_capture("[ui]\nmouse_capture = false\n"),
            Some(false)
        );
        assert_eq!(
            parse_mouse_capture("[ui]\nmouse_capture = true\n"),
            Some(true)
        );
    }

    #[test]
    fn ignores_missing_or_invalid_settings() {
        for text in [
            "",
            "[ui]\n",
            "# [ui]\n# mouse_capture = false\n",
            "mouse_capture = false\n",
            "[ui]\nmouse_capture = \"false\"\n",
            "[ui\nmouse_capture = false\n",
        ] {
            assert_eq!(parse_mouse_capture(text), None, "{text:?}");
        }
    }
}
