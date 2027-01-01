//! Scrolling the detail pane and popup.

use crate::app::App;
use ratatui::layout::Rect;

/// Where the detail is scrolled to, and what the last frame drew.
#[derive(Default)]
pub struct DetailScroll {
    /// The bead `offset` belongs to; another bead starts at the top.
    bead: Option<String>,
    offset: u16,
    /// The furthest offset: 0 when everything fits.
    pub max: u16,
    rows: u16,
    /// Where the detail was drawn, if it was.
    pub area: Option<Rect>,
    /// It was drawn over the board, so page keys scroll it and not the list.
    pub popup: bool,
}

impl App {
    /// Record a frame showing `lines` lines in `rows` rows, and return the
    /// offset to draw it at.
    pub fn place_detail(&mut self, area: Rect, rows: u16, lines: usize, popup: bool) -> u16 {
        let s = &mut self.detail_scroll;
        if s.bead != self.selected {
            s.bead = self.selected.clone();
            s.offset = 0;
        }
        s.max = u16::try_from(lines)
            .unwrap_or(u16::MAX)
            .saturating_sub(rows);
        s.offset = s.offset.min(s.max);
        s.rows = rows;
        s.area = Some(area);
        s.popup = popup;
        s.offset
    }

    pub fn scroll_detail(&mut self, delta: i32) {
        let s = &mut self.detail_scroll;
        if s.area.is_some() {
            s.offset = (i32::from(s.offset) + delta).clamp(0, i32::from(s.max)) as u16;
        }
    }

    /// A page of the detail, keeping one line of overlap.
    pub fn detail_page(&self) -> i32 {
        i32::from(self.detail_scroll.rows).saturating_sub(1).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mode, Scope};

    #[test]
    fn scroll_stays_in_range_and_resets_for_another_bead() {
        let mut a = App::new(Mode::Dock, Scope::Repo);
        a.scroll_detail(5);
        a.selected = Some("x-1".into());
        let area = Rect::new(0, 0, 20, 12);
        assert_eq!(a.place_detail(area, 10, 25, true), 0);
        a.scroll_detail(a.detail_page());
        assert_eq!(a.place_detail(area, 10, 25, true), 9);
        a.scroll_detail(100);
        assert_eq!(a.place_detail(area, 10, 25, true), 15);
        assert_eq!(a.place_detail(area, 10, 12, true), 2);
        a.selected = Some("x-2".into());
        assert_eq!(a.place_detail(area, 10, 25, true), 0);
        a.scroll_detail(-3);
        assert_eq!(a.place_detail(area, 10, 25, true), 0);
    }
}
