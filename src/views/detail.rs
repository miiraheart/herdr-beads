//! The detail pane/modal: full bead info, enriched by `bd show` when cached.

use crate::app::App;
use crate::bd::types::Bead;
use crate::model::{status_glyph, status_label};
use crate::ui::theme;
use crate::ui::widgets::centered_rect;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

/// One `Line` per source line. A `Span` holding `\n` renders as one run-on
/// paragraph, so multi-line bead text has to be split before it reaches the
/// `Paragraph`. `\r\n` and lone `\r` endings count as line breaks too.
fn text_lines(text: &str, style: Style) -> Vec<Line<'static>> {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(|l| Line::from(Span::styled(l.to_string(), style)))
        .collect()
}

pub fn build_lines(b: &Bead) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(Span::styled(
        b.id.clone(),
        Style::default().fg(theme::p().overlay1),
    )));
    lines.push(Line::from(Span::styled(
        b.title.clone(),
        Style::default()
            .fg(theme::p().text)
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled(
            format!("{} {}", status_glyph(&b.status), status_label(&b.status)),
            Style::default().fg(theme::status_color(&b.status)),
        ),
        Span::raw("   "),
        Span::styled(
            theme::priority_glyph(b.priority).to_string(),
            Style::default().fg(theme::priority_color(b.priority)),
        ),
        Span::raw("   "),
        Span::styled(
            b.issue_type.clone(),
            Style::default().fg(theme::p().subtext),
        ),
        Span::raw("   "),
        Span::styled(
            format!("@{}", b.assignee()),
            Style::default().fg(theme::p().overlay0),
        ),
    ]));
    if let (Some(c), Some(u)) = (&b.created_at, &b.updated_at) {
        lines.push(Line::from(Span::styled(
            format!("created {c} · updated {u}"),
            Style::default().fg(theme::p().overlay0),
        )));
    }
    lines.push(Line::raw(""));
    for (title, text) in [("Description", &b.description), ("Notes", &b.notes)] {
        if text.is_empty() {
            continue;
        }
        lines.push(heading(title.to_string()));
        lines.extend(text_lines(text, Style::default().fg(theme::p().subtext)));
        lines.push(Line::raw(""));
    }
    if b.is_blocked {
        let by = if b.blocked_by.is_empty() {
            "another bead".to_string()
        } else {
            b.blocked_by.join(", ")
        };
        lines.push(Line::from(Span::styled(
            format!("⛔ Blocked by: {by}"),
            Style::default().fg(theme::p().red),
        )));
        lines.push(Line::raw(""));
    }
    if !b.dependencies.is_empty() {
        lines.push(heading(format!("Dependencies ({})", b.dependencies.len())));
        for d in &b.dependencies {
            lines.push(Line::from(Span::styled(
                format!("  • {}", d.label()),
                Style::default().fg(theme::p().subtext),
            )));
        }
        lines.push(Line::raw(""));
    }
    lines.push(Line::from(Span::styled(
        format!(
            "deps {} · dependents {} · comments {}",
            b.dependency_count, b.dependent_count, b.comment_count
        ),
        Style::default().fg(theme::p().overlay0),
    )));
    lines.extend(comment_lines(b));
    lines
}

fn heading(text: String) -> Line<'static> {
    Line::from(Span::styled(text, Style::default().fg(theme::p().yellow)))
}

fn comment_lines(b: &Bead) -> Vec<Line<'static>> {
    if b.comment_count == 0 {
        return Vec::new();
    }
    let faint = Style::default().fg(theme::p().overlay0);
    let mut lines = vec![
        Line::raw(""),
        heading(format!("Comments ({})", b.comment_count)),
    ];
    if let Some(e) = &b.comments_error {
        lines.extend(text_lines(e, Style::default().fg(theme::p().red)));
    } else if b.comments.is_empty() {
        lines.push(Line::from(Span::styled("loading...", faint)));
    }
    for (i, c) in b.comments.iter().enumerate() {
        if i > 0 {
            lines.push(Line::raw(""));
        }
        let when = c.created_at.as_deref().unwrap_or("");
        lines.push(Line::from(Span::styled(
            format!("{} · {when}", c.author),
            faint,
        )));
        lines.extend(text_lines(&c.text, Style::default().fg(theme::p().subtext)));
    }
    lines
}

fn lines_for(app: &App) -> Vec<Line<'static>> {
    match app.detail_bead() {
        Some(b) => build_lines(&b),
        None => vec![Line::from(Span::styled(
            "no selection",
            Style::default().fg(theme::p().overlay0),
        ))],
    }
}

pub fn render_side(f: &mut Frame, area: Rect, app: &mut App) {
    render(f, area, app, false);
}

pub fn render_modal(f: &mut Frame, area: Rect, app: &mut App) {
    let rect = centered_rect(70, 80, area);
    f.render_widget(Clear, rect);
    render(f, rect, app, true);
}

/// Draw the detail in `rect`, scrolled. The title names the scroll keys only
/// when there is more than fits.
fn render(f: &mut Frame, rect: Rect, app: &mut App, popup: bool) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .style(Style::default().bg(Color::Reset));
    let inner = block.inner(rect);
    let text = Paragraph::new(lines_for(app)).wrap(Wrap { trim: false });
    let offset = app.place_detail(rect, inner.height, text.line_count(inner.width), popup);
    let (title, border) = match (popup, app.detail_scroll.max > 0) {
        (true, true) => (" Detail - Ctrl+d/u scroll, Esc close ", theme::p().mauve),
        (true, false) => (" Detail - Esc to close ", theme::p().mauve),
        (false, true) => (" Detail - PgDn/PgUp scroll ", theme::p().surface2),
        (false, false) => (" Detail ", theme::p().surface2),
    };
    let block = block.title(title).border_style(Style::default().fg(border));
    f.render_widget(block, rect);
    f.render_widget(text.scroll((offset, 0)), inner);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.to_string()).collect()
    }

    #[test]
    fn text_lines_keeps_each_line_and_blank_lines() {
        let got = text_lines("Intro\n\n- one\n- two", Style::default());
        assert_eq!(plain(&got), ["Intro", "", "- one", "- two"]);
    }

    #[test]
    fn text_lines_strips_crlf() {
        let got = text_lines("a\r\n\r\nb\r\n", Style::default());
        assert_eq!(plain(&got), ["a", "", "b"]);
    }

    #[test]
    fn text_lines_splits_lone_cr() {
        let got = text_lines("a\rb", Style::default());
        assert_eq!(plain(&got), ["a", "b"]);
    }

    #[test]
    fn no_line_holds_a_newline() {
        let b: Bead = serde_json::from_str(
            r#"{"id":"x-1","title":"t","description":"first\nsecond\r\nthird"}"#,
        )
        .unwrap();
        let text = plain(&build_lines(&b));
        assert!(text.iter().all(|l| !l.contains('\n') && !l.contains('\r')));
        let at = text.iter().position(|l| l == "Description").unwrap();
        assert_eq!(text[at + 1..at + 4], ["first", "second", "third"]);
    }

    #[test]
    fn shows_notes_and_each_comment() {
        let b: Bead = serde_json::from_str(
            r#"{"id":"x-1","title":"t","notes":"n1\nn2","comment_count":2,"comments":[
                {"author":"Sam","text":"a\nb","created_at":"2026-01-02"},
                {"author":"Kim","text":"c","created_at":"2026-01-03"}]}"#,
        )
        .unwrap();
        let text = plain(&build_lines(&b));
        let notes = text.iter().position(|l| l == "Notes").unwrap();
        assert_eq!(text[notes + 1..notes + 3], ["n1", "n2"]);
        let at = text.iter().position(|l| l == "Comments (2)").unwrap();
        assert_eq!(
            text[at + 1..],
            ["Sam · 2026-01-02", "a", "b", "", "Kim · 2026-01-03", "c"]
        );
    }

    #[test]
    fn says_when_comments_are_loading_or_failed() {
        let mut b: Bead =
            serde_json::from_str(r#"{"id":"x-1","title":"t","comment_count":1}"#).unwrap();
        assert_eq!(plain(&build_lines(&b)).last().unwrap(), "loading...");
        b.comments_error = Some("bd broke".into());
        assert_eq!(plain(&build_lines(&b)).last().unwrap(), "bd broke");
    }
}
