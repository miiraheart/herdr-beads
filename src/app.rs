//! Central application state and all board logic (bd-backed). Rendering lives
//! in `ui`/`views`; this module owns state, navigation, and mutations.

use crate::app_detail::DetailScroll;
use crate::bd;
use crate::bd::events::Record;
use crate::bd::types::Bead;
use crate::config::Config;
use crate::form::CreateForm;
use crate::input::{Input, InputKind};
use crate::model::{status_rank, Mode, Scope, SortKey, View, STATUS_ORDER};
use crate::writer::Writer;

/// The status line while a reload runs in the background.
pub const LOADING: &str = "loading...";
use ratatui::layout::Rect;
use std::collections::{HashMap, HashSet, VecDeque};

/// Rects captured during render for mouse hit-testing.
#[derive(Default)]
pub struct Hits {
    pub tabs: Vec<(View, Rect)>,
    pub rows: Vec<(String, Rect)>,
}

impl Hits {
    pub fn clear(&mut self) {
        self.tabs.clear();
        self.rows.clear();
    }
}

pub struct App {
    #[allow(dead_code)]
    pub mode: Mode,
    pub scope: Scope,
    pub view: View,
    pub beads: Vec<Bead>,
    pub selected: Option<String>,
    pub collapsed: HashSet<String>,
    pub show_closed: bool,
    pub sort: SortKey,
    pub filter: String,
    pub move_mode: bool,
    pub show_detail: bool,
    pub detail_modal: bool,
    pub detail_cache: HashMap<String, Bead>,
    pub detail_scroll: DetailScroll,
    pub input: Option<Input>,
    pub create_form: Option<CreateForm>,
    pub show_help: bool,
    /// When true, digits 1-9 set the selected bead's status (see `pick_status`).
    pub status_pick: bool,
    /// A `g` was pressed and we are waiting for the second key of `gg`.
    pub g_pending: bool,
    /// Rows of the last rendered body, so page motions match what you see.
    pub viewport_rows: u16,
    pub status_msg: String,
    /// bd's events journal is being followed, so the board updates by itself.
    pub live: bool,
    /// Records applied recently, replayed on top of a background reload.
    pub recent: VecDeque<Record>,
    /// The board needs a full reload, done in the background.
    pub reload_wanted: bool,
    /// A bead whose `bd show` the detail pane is waiting for.
    pub detail_wanted: Option<String>,
    pub detail_loading: HashSet<String>,
    /// Runs bd writes in the background.
    pub writer: Writer,
    pub should_quit: bool,
    pub hits: Hits,
    /// Columns per nesting level in the List view; 0 means a flat list.
    pub list_indent: usize,
    /// Why `config.toml` could not be used, shown in the status line.
    pub config_error: Option<String>,
}

impl App {
    /// A board with default settings; `main` applies `config.toml` on top.
    pub fn new(mode: Mode, scope: Scope) -> Self {
        let mut app = App {
            mode,
            scope,
            view: mode.default_view(),
            beads: Vec::new(),
            selected: None,
            collapsed: HashSet::new(),
            show_closed: false,
            sort: SortKey::Status,
            filter: String::new(),
            move_mode: false,
            show_detail: mode == Mode::Popup,
            detail_modal: false,
            detail_cache: HashMap::new(),
            detail_scroll: DetailScroll::default(),
            input: None,
            create_form: None,
            show_help: false,
            status_pick: false,
            g_pending: false,
            viewport_rows: 20,
            status_msg: String::new(),
            live: false,
            recent: VecDeque::new(),
            reload_wanted: false,
            detail_wanted: None,
            detail_loading: HashSet::new(),
            writer: Writer::start(),
            should_quit: false,
            hits: Hits::default(),
            list_indent: 0,
            config_error: None,
        };
        app.reload();
        app
    }

    /// The status line for a failed load.
    pub(crate) fn load_error(scope: Scope, error: &str) -> String {
        let first = error.lines().next().unwrap_or("");
        if scope == Scope::Global && (first.contains("shared-server") || first.contains("--global"))
        {
            "global needs a shared-server bd DB (not configured) - S = repo".into()
        } else {
            format!("bd: {}", first.chars().take(90).collect::<String>())
        }
    }

    // ---------------------------------------------------------- data

    /// Reload the board in the background (see `App::apply_snapshot`).
    pub fn reload(&mut self) {
        self.reload_wanted = true;
        self.status_msg = LOADING.into();
        self.detail_cache.clear();
    }

    fn passes_filter(&self, b: &Bead) -> bool {
        self.filter.is_empty() || b.haystack().contains(&self.filter.to_lowercase())
    }

    fn is_visible(&self, b: &Bead) -> bool {
        self.passes_filter(b) && (self.show_closed || !b.is_closed())
    }

    /// Board statuses in column order: known board statuses (minus closed unless
    /// shown) plus any custom statuses present among visible beads.
    pub fn board_statuses(&self) -> Vec<String> {
        let mut v: Vec<String> = STATUS_ORDER
            .iter()
            .filter(|s| self.show_closed || **s != "closed")
            .map(|s| s.to_string())
            .collect();
        for b in &self.beads {
            if self.is_visible(b) && !v.iter().any(|s| s == &b.status) {
                v.push(b.status.clone());
            }
        }
        v
    }

    pub fn apply_config(&mut self, (config, error): (Config, Option<String>)) {
        self.list_indent = config.list_indent;
        self.config_error = error;
    }

    /// Visible bead ids in a status, in `tree_in` order.
    pub fn ids_in(&self, status: &str) -> Vec<String> {
        self.tree_in(status).into_iter().map(|(id, _)| id).collect()
    }

    /// Visible beads in a status with their nesting depth, sorted by priority
    /// then most-recent. In the List view with `list_indent` above 0, each bead
    /// follows its parent, and a bead whose parent is not in this group starts
    /// at depth 0. Otherwise every bead is at depth 0.
    pub fn tree_in(&self, status: &str) -> Vec<(String, usize)> {
        let mut v: Vec<&Bead> = self
            .beads
            .iter()
            .filter(|b| b.status == status && self.is_visible(b))
            .collect();
        v.sort_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        if self.list_indent == 0 || self.view != View::List {
            return v.into_iter().map(|b| (b.id.clone(), 0)).collect();
        }
        let in_group: HashSet<&str> = v.iter().map(|b| b.id.as_str()).collect();
        let mut roots: Vec<&Bead> = Vec::new();
        let mut children: HashMap<&str, Vec<&Bead>> = HashMap::new();
        for b in &v {
            match b
                .parent
                .as_deref()
                .filter(|p| *p != b.id && in_group.contains(p))
            {
                Some(p) => children.entry(p).or_default().push(b),
                None => roots.push(b),
            }
        }

        let mut out: Vec<(String, usize)> = Vec::with_capacity(v.len());
        let mut seen: HashSet<&str> = HashSet::new();
        // Beads in a parent cycle have no root, so after the roots any bead
        // not yet listed starts its own walk at depth 0.
        for start in roots.into_iter().chain(v.iter().copied()) {
            let mut stack = vec![(start, 0)];
            while let Some((b, depth)) = stack.pop() {
                if !seen.insert(b.id.as_str()) {
                    continue;
                }
                out.push((b.id.clone(), depth));
                if let Some(kids) = children.get(b.id.as_str()) {
                    // Reversed so the first child pops first.
                    stack.extend(kids.iter().rev().map(|c| (*c, depth + 1)));
                }
            }
        }
        out
    }

    /// Kanban columns: (status, ids), empty columns included.
    pub fn columns(&self) -> Vec<(String, Vec<String>)> {
        self.board_statuses()
            .into_iter()
            .map(|s| {
                let ids = self.ids_in(&s);
                (s, ids)
            })
            .collect()
    }

    /// Linear order for list/table navigation and selection resolution.
    pub fn flat_order(&self) -> Vec<String> {
        match self.view {
            View::Table => {
                let mut v: Vec<&Bead> = self.beads.iter().filter(|b| self.is_visible(b)).collect();
                match self.sort {
                    SortKey::Status => v.sort_by(|a, b| {
                        status_rank(&a.status)
                            .cmp(&status_rank(&b.status))
                            .then_with(|| a.priority.cmp(&b.priority))
                    }),
                    SortKey::Priority => v.sort_by(|a, b| {
                        a.priority
                            .cmp(&b.priority)
                            .then_with(|| b.updated_at.cmp(&a.updated_at))
                    }),
                    SortKey::Changed => v.sort_by(|a, b| b.updated_at.cmp(&a.updated_at)),
                }
                v.into_iter().map(|b| b.id.clone()).collect()
            }
            _ => {
                // List/Kanban: grouped by status, collapsed groups omit members.
                let mut out = Vec::new();
                for s in self.board_statuses() {
                    if self.collapsed.contains(&s) {
                        continue;
                    }
                    out.extend(self.ids_in(&s));
                }
                out
            }
        }
    }

    // ---------------------------------------------------------- selection

    /// Where the selection sits in the current order.
    pub(crate) fn selected_pos(&self) -> Option<usize> {
        let id = self.selected.as_ref()?;
        self.flat_order().iter().position(|o| o == id)
    }

    /// Keep the selection after the beads changed. When its bead left the
    /// view (closed, deleted, filtered), take the bead now at its place
    /// instead of jumping back to the top.
    pub(crate) fn reselect_near(&mut self, pos: Option<usize>) {
        let order = self.flat_order();
        if self.selected.as_ref().is_some_and(|id| order.contains(id)) {
            return;
        }
        let last = order.len().saturating_sub(1);
        self.selected = pos
            .and_then(|p| order.get(p.min(last)))
            .or_else(|| order.first())
            .cloned();
    }

    pub(crate) fn ensure_selected(&mut self) {
        let order = self.flat_order();
        let ok = self
            .selected
            .as_ref()
            .map(|id| order.iter().any(|o| o == id))
            .unwrap_or(false);
        if !ok {
            self.selected = order.first().cloned();
        }
    }

    pub fn selected_bead(&self) -> Option<&Bead> {
        let id = self.selected.as_ref()?;
        self.beads.iter().find(|b| &b.id == id)
    }

    /// The bead to show in the detail pane, enriched by `bd show` when cached.
    pub fn detail_bead(&self) -> Option<Bead> {
        let id = self.selected.as_ref()?;
        let board = self.selected_bead();
        let mut b = self
            .detail_cache
            .get(id)
            .cloned()
            .or_else(|| board.cloned())?;
        // `bd show` has no blocked state; the board's copy does.
        if let Some(board) = board {
            b.is_blocked = board.is_blocked;
            b.blocked_by = board.blocked_by.clone();
        }
        Some(b)
    }

    /// Ask for the selected bead's `bd show` when the detail pane needs it;
    /// it loads in the background and lands in `detail_cache`. A cached bead
    /// is asked for again when it got comments since.
    pub(crate) fn refresh_detail(&mut self) {
        if !(self.show_detail || self.detail_modal) {
            return;
        }
        if let Some(id) = self.selected.clone() {
            let cached = self.detail_cache.get(&id);
            let fresh = cached.is_some_and(|b| !b.comments_stale());
            if !fresh && self.detail_loading.insert(id.clone()) {
                self.detail_wanted = Some(id);
            }
        }
    }

    fn locate_kanban(&self, id: &str) -> Option<(usize, usize)> {
        for (ci, (_s, ids)) in self.columns().iter().enumerate() {
            if let Some(ri) = ids.iter().position(|x| x == id) {
                return Some((ci, ri));
            }
        }
        None
    }

    // ---------------------------------------------------------- navigation

    pub fn nav_vert(&mut self, delta: i32) {
        if self.view == View::Kanban {
            let cols = self.columns();
            let (ci, ri) = self
                .selected
                .as_ref()
                .and_then(|id| self.locate_kanban(id))
                .unwrap_or((0, 0));
            if let Some((_s, ids)) = cols.get(ci) {
                if !ids.is_empty() {
                    let ni = (ri as i32 + delta).clamp(0, ids.len() as i32 - 1) as usize;
                    self.selected = Some(ids[ni].clone());
                }
            }
        } else {
            let order = self.flat_order();
            if order.is_empty() {
                return;
            }
            let cur = self
                .selected
                .as_ref()
                .and_then(|id| order.iter().position(|o| o == id))
                .unwrap_or(0);
            let ni = (cur as i32 + delta).clamp(0, order.len() as i32 - 1) as usize;
            self.selected = Some(order[ni].clone());
        }
        self.refresh_detail();
    }

    pub fn nav_horiz(&mut self, dir: i32) {
        match self.view {
            View::Kanban => {
                let cols = self.columns();
                if cols.is_empty() {
                    return;
                }
                let (ci, ri) = self
                    .selected
                    .as_ref()
                    .and_then(|id| self.locate_kanban(id))
                    .unwrap_or((0, 0));
                let nci = (ci as i32 + dir).clamp(0, cols.len() as i32 - 1) as usize;
                let (_s, ids) = &cols[nci];
                if !ids.is_empty() {
                    let nri = ri.min(ids.len() - 1);
                    self.selected = Some(ids[nri].clone());
                }
                self.refresh_detail();
            }
            View::List => {
                // Collapse (h) / expand (l) the selected bead's group.
                if let Some(b) = self.selected_bead() {
                    let s = b.status.clone();
                    if dir < 0 {
                        self.collapsed.insert(s);
                        self.ensure_selected();
                    } else {
                        self.collapsed.remove(&s);
                    }
                }
            }
            View::Table => {}
        }
    }

    pub fn jump_group(&mut self, n: usize) {
        let statuses = self.board_statuses();
        if let Some(s) = statuses.get(n) {
            if let Some(first) = self.ids_in(s).first() {
                self.selected = Some(first.clone());
                self.refresh_detail();
            }
        }
    }

    /// Jump to the first bead of the previous/next non-empty status group.
    pub fn jump_group_rel(&mut self, dir: i32) {
        let statuses = self.board_statuses();
        if statuses.is_empty() {
            return;
        }
        let cur = self.selected_bead().map(|b| b.status.clone());
        let cur_idx = cur
            .and_then(|s| statuses.iter().position(|x| *x == s))
            .unwrap_or(0) as i32;
        let n = statuses.len() as i32;
        for step in 1..=n {
            let i = (cur_idx + dir * step).rem_euclid(n) as usize;
            if let Some(first) = self.ids_in(&statuses[i]).first() {
                self.selected = Some(first.clone());
                self.refresh_detail();
                return;
            }
        }
    }

    // ---------------------------------------------------------- mutations

    /// Run a bd write in the background, showing `pending` until it is done
    /// (see `finish_writes`).
    fn write(
        &mut self,
        pending: String,
        job: impl FnOnce(Scope) -> anyhow::Result<String> + Send + 'static,
    ) {
        self.status_msg = pending;
        let scope = self.scope;
        self.writer.submit(move || job(scope), None);
    }

    /// Take finished writes. With live updates on, the journal brings the
    /// change; otherwise the board reloads in the background.
    pub fn finish_writes(&mut self) {
        for done in self.writer.poll() {
            match done.result {
                Ok(msg) => {
                    self.status_msg = msg;
                    if self.scope == Scope::Global || !self.live {
                        self.reload_wanted = true;
                    }
                }
                Err(e) => {
                    self.status_msg = format!("bd error: {e}");
                    if done.form.is_some() {
                        self.create_form = done.form;
                    }
                }
            }
        }
    }

    pub fn claim_selected(&mut self) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        self.write("claiming...".into(), move |scope| {
            bd::claim(scope, &id).map(|_| "claimed".into())
        });
    }

    /// Toggle this pane between docked and fullscreen via herdr's native zoom.
    /// herdr owns the zoom state; we run it on the pane we live in (HERDR_PANE_ID),
    /// falling back to the focused pane when the env var is absent.
    pub fn toggle_zoom(&mut self) {
        let bin = std::env::var("HERDR_BIN_PATH").unwrap_or_else(|_| "herdr".to_string());
        let pane = std::env::var("HERDR_PANE_ID").unwrap_or_default();
        let mut cmd = std::process::Command::new(&bin);
        cmd.args(["pane", "zoom", "--toggle"]);
        if pane.is_empty() {
            cmd.arg("--current");
        } else {
            cmd.args(["--pane", &pane]);
        }
        // Silent on success (no status message); only surface real failures.
        match cmd.output() {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                self.status_msg =
                    format!("zoom: {}", err.trim().chars().take(80).collect::<String>());
            }
            Err(e) => self.status_msg = format!("zoom: {e}"),
        }
    }

    pub fn retag(&mut self, dir: i32) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        let Some(cur) = self.selected_bead().map(|b| b.status.clone()) else {
            return;
        };
        let statuses = self.board_statuses();
        let Some(idx) = statuses.iter().position(|s| *s == cur) else {
            return;
        };
        let ni = (idx as i32 + dir).clamp(0, statuses.len() as i32 - 1) as usize;
        if ni == idx {
            return;
        }
        let target = statuses[ni].clone();
        self.write(format!("→ {target}..."), move |scope| {
            bd::set_status(scope, &id, &target).map(|_| format!("→ {target}"))
        });
    }

    // ---------------------------------------------------------- input

    pub fn open_create_form(&mut self) {
        let epics: Vec<(String, String)> = self
            .beads
            .iter()
            .filter(|b| b.issue_type == "epic" && !b.is_closed())
            .map(|b| (b.id.clone(), b.title.clone()))
            .collect();
        self.create_form = Some(CreateForm::new(epics));
    }

    /// Reopen the create form pre-filled from the selected bead to edit it.
    /// Saving sends only the fields that changed (see `bd::update_bead`).
    pub fn open_edit_form(&mut self) {
        let Some(b) = self.selected_bead().cloned() else {
            return;
        };
        let epics: Vec<(String, String)> = self
            .beads
            .iter()
            .filter(|e| e.issue_type == "epic" && !e.is_closed() && e.id != b.id)
            .map(|e| (e.id.clone(), e.title.clone()))
            .collect();
        let mut f = CreateForm::new(epics);
        f.title = b.title.clone();
        f.description = b.description.clone();
        f.assignee = b.assigned.clone().unwrap_or_default();
        f.labels = b.labels.join(",");
        f.epic_idx = b
            .parent
            .as_ref()
            .and_then(|p| f.epics.iter().position(|(id, _)| id == p))
            .map_or(0, |i| i + 1);
        f.type_idx = crate::form::TYPES
            .iter()
            .position(|t| *t == b.issue_type)
            .unwrap_or(0);
        f.priority = b.priority.min(4);
        f.deferred = b.status == "deferred";
        f.edit_id = Some(b.id.clone());
        f.before = Some(f.new_bead());
        self.create_form = Some(f);
    }

    /// Set the selected bead's status to the n-th board status (status picker).
    pub fn pick_status(&mut self, n: usize) {
        self.status_pick = false;
        let statuses = self.board_statuses();
        let Some(status) = statuses.get(n).cloned() else {
            return;
        };
        let Some(id) = self.selected.clone() else {
            return;
        };
        self.write(format!("-> {status}..."), move |scope| {
            bd::set_status(scope, &id, &status).map(|_| format!("-> {status}"))
        });
    }

    /// Focus the selected bead's status group: collapse every other group, or
    /// expand all again when already focused. A no-op-friendly solo toggle.
    pub fn focus_status(&mut self) {
        let Some(cur) = self.selected_bead().map(|b| b.status.clone()) else {
            return;
        };
        let all = self.board_statuses();
        let others_collapsed = all
            .iter()
            .filter(|s| **s != cur)
            .all(|s| self.collapsed.contains(s));
        if others_collapsed {
            self.collapsed.clear();
            self.status_msg = "showing all".into();
        } else {
            self.collapsed = all.into_iter().filter(|s| s != &cur).collect();
            self.status_msg = format!("focus {cur}");
        }
        self.ensure_selected();
    }

    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.ensure_selected();
    }

    pub fn submit_create_form(&mut self) {
        let Some(f) = self.create_form.take() else {
            return;
        };
        if f.title.trim().is_empty() {
            self.status_msg = "title required".into();
            self.create_form = Some(f);
            return;
        }
        let scope = self.scope;
        let nb = f.new_bead();
        let before = f.before.clone();
        let pending = match &f.edit_id {
            Some(id) => format!("updating {id}..."),
            None => "creating...".to_string(),
        };
        let edit_id = f.edit_id.clone();
        self.status_msg = pending;
        self.writer.submit(
            move || match (edit_id, before) {
                (Some(id), Some(before)) => {
                    bd::update_bead(scope, &id, &nb, &before).map(|saved| {
                        if saved {
                            format!("updated {id}")
                        } else {
                            "no changes".to_string()
                        }
                    })
                }
                _ => bd::create(scope, &nb).map(|_| format!("created {}", nb.issue_type)),
            },
            Some(f),
        );
    }

    pub fn open_input(&mut self, kind: InputKind) {
        let title = match &kind {
            InputKind::Filter => "Filter".into(),
            InputKind::CloseReason(_) => "Close reason (required)".into(),
            InputKind::Note(_) => "Note".into(),
            InputKind::Priority(_) => "Priority 0-4".into(),
            InputKind::Comment(_) => "Comment".into(),
        };
        let buffer = if let InputKind::Filter = kind {
            self.filter.clone()
        } else {
            String::new()
        };
        self.input = Some(Input {
            kind,
            title,
            buffer,
        });
    }

    pub fn submit_input(&mut self) {
        let Some(inp) = self.input.take() else { return };
        let buf = inp.buffer.trim().to_string();
        match inp.kind {
            InputKind::Filter => {
                self.filter = buf;
                self.ensure_selected();
            }
            InputKind::CloseReason(id) => {
                if buf.is_empty() {
                    // bd rule: reason must not be blank. Re-open the prompt.
                    self.status_msg = "close needs a reason".into();
                    self.open_input(InputKind::CloseReason(id));
                    return;
                }
                // The bead leaves the board, so its detail popup goes too.
                if self.selected.as_deref() == Some(id.as_str()) {
                    self.detail_modal = false;
                }
                self.write("closing...".into(), move |scope| {
                    bd::close(scope, &id, &buf).map(|_| "closed".into())
                });
            }
            InputKind::Note(id) => {
                if !buf.is_empty() {
                    self.write("noting...".into(), move |scope| {
                        bd::add_note(scope, &id, &buf).map(|_| "noted".into())
                    });
                }
            }
            InputKind::Priority(id) => match buf.parse::<u8>() {
                Ok(p) if p <= 4 => {
                    self.write(format!("priority {p}..."), move |scope| {
                        bd::set_priority(scope, &id, p).map(|_| format!("priority {p}"))
                    });
                }
                _ => self.status_msg = "priority must be 0-4".into(),
            },
            InputKind::Comment(id) => {
                if !buf.is_empty() {
                    self.write("commenting...".into(), move |scope| {
                        bd::add_comment(scope, &id, &buf).map(|_| "commented".into())
                    });
                }
            }
        }
    }

    // ---------------------------------------------------------- scope/view

    pub fn toggle_scope(&mut self) {
        self.scope = self.scope.toggled();
        // The other scope's beads must not show under this one's label.
        self.beads.clear();
        self.detail_loading.clear();
        self.reload();
    }

    pub fn toggle_closed(&mut self) {
        self.show_closed = !self.show_closed;
        self.reload();
    }

    pub fn set_view(&mut self, v: View) {
        self.view = v;
        self.ensure_selected();
        self.refresh_detail();
    }

    pub fn select(&mut self, id: String) {
        self.selected = Some(id);
        self.refresh_detail();
    }

    pub fn open_detail(&mut self) {
        self.detail_modal = true;
        self.refresh_detail();
    }

    /// Half a screen, the way vim's Ctrl-d moves. Never zero, or the key
    /// would look broken on a very short pane.
    pub fn half_page(&self) -> i32 {
        ((self.viewport_rows / 2) as i32).max(1)
    }

    pub fn page(&self) -> i32 {
        (self.viewport_rows as i32).max(1)
    }

    /// Jump to the first or last column of the board. Kanban only; the other
    /// views have a single column, where it would be a no-op.
    pub fn nav_edge_column(&mut self, last: bool) {
        if self.view != View::Kanban {
            return;
        }
        let cols = self.columns().len() as i32;
        self.nav_horiz(if last { cols } else { -cols });
    }

    /// Copy the selected bead id to the system clipboard, so it can be pasted
    /// into a commit message or a `bd` command.
    pub fn yank_id(&mut self) {
        let Some(id) = self.selected.clone() else {
            self.status_msg = "nothing selected".into();
            return;
        };
        let candidates: [(&str, &[&str]); 3] = [
            ("pbcopy", &[]),
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
        ];
        for (bin, args) in candidates {
            let mut child = match std::process::Command::new(bin)
                .args(args)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                Ok(c) => c,
                Err(_) => continue,
            };
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(id.as_bytes());
            }
            let _ = child.wait();
            self.status_msg = format!("yanked {id}");
            return;
        }
        self.status_msg = "no clipboard tool (pbcopy, wl-copy, xclip)".into();
    }

    pub fn toggle_detail(&mut self) {
        if self.view == View::Kanban {
            self.detail_modal = !self.detail_modal;
        } else {
            self.show_detail = !self.show_detail;
        }
        self.refresh_detail();
    }

    /// The opt-in marker the tab.created hook looks for.
    fn auto_dock_marker() -> Option<std::path::PathBuf> {
        crate::config::plugin_config_dir().map(|d| d.join("auto-dock"))
    }

    pub fn auto_dock_enabled(&self) -> bool {
        Self::auto_dock_marker().is_some_and(|p| p.exists())
    }

    /// Turn auto-dock on or off. The hook reads the marker on each tab.created,
    /// so the change applies to the next tab with no reload.
    pub fn toggle_auto_dock(&mut self) {
        let Some(path) = Self::auto_dock_marker() else {
            self.status_msg = "auto-dock needs herdr (no plugin config dir)".into();
            return;
        };
        if path.exists() {
            match std::fs::remove_file(&path) {
                Ok(()) => self.status_msg = "auto-dock off".into(),
                Err(e) => self.status_msg = format!("auto-dock: {e}"),
            }
            return;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::write(&path, "") {
            Ok(()) => self.status_msg = "auto-dock on: new tabs open the dock".into(),
            Err(e) => self.status_msg = format!("auto-dock: {e}"),
        }
    }
}

#[cfg(test)]
mod auto_dock_tests {
    use super::*;
    use crate::model::{Mode, Scope};

    /// One test, not two: HERDR_PLUGIN_CONFIG_DIR is process-global, so
    /// parallel tests that set and clear it race each other.
    ///
    /// The marker is the contract between this toggle and the tab.created
    /// hook, so the round trip has to leave the directory as it found it.
    #[test]
    fn toggles_the_marker_and_reports_when_unconfigured() {
        let dir = std::env::temp_dir().join(format!("hb-auto-dock-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("HERDR_PLUGIN_CONFIG_DIR", &dir);

        let mut app = App::new(Mode::Dock, Scope::Repo);
        assert!(!app.auto_dock_enabled(), "starts off");

        app.toggle_auto_dock();
        assert!(app.auto_dock_enabled(), "on after the first press");
        assert!(dir.join("auto-dock").exists());

        app.toggle_auto_dock();
        assert!(!app.auto_dock_enabled(), "off after the second");
        assert!(!dir.join("auto-dock").exists());

        // Outside herdr there is no config dir, so the toggle has to say so
        // instead of silently doing nothing.
        std::env::remove_var("HERDR_PLUGIN_CONFIG_DIR");
        app.toggle_auto_dock();
        assert!(!app.auto_dock_enabled());
        assert!(app.status_msg.contains("needs herdr"));

        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod tree_tests {
    use super::*;
    use crate::model::{Mode, Scope};

    fn bead(id: &str, priority: u8, parent: Option<&str>) -> Bead {
        Bead {
            id: id.into(),
            status: "open".into(),
            priority,
            parent: parent.map(Into::into),
            ..Default::default()
        }
    }

    #[test]
    fn children_follow_their_parent_one_level_deeper() {
        let mut app = App::new(Mode::Dock, Scope::Repo);
        app.list_indent = 2;
        app.beads = vec![
            bead("child-p0", 0, Some("epic")),
            bead("epic", 2, None),
            bead("grandchild", 1, Some("child-p0")),
            bead("loose", 1, None),
            bead("child-p3", 3, Some("epic")),
            // Parent is in another group, so it starts at depth 0.
            bead("orphan", 4, Some("elsewhere")),
            // A parent cycle still lists both beads, and a bead that names
            // itself as parent is a root.
            bead("cycle-a", 4, Some("cycle-b")),
            bead("cycle-b", 4, Some("cycle-a")),
            bead("self-parent", 0, Some("self-parent")),
        ];
        let tree = app.tree_in("open");
        let got: Vec<(&str, usize)> = tree.iter().map(|(id, d)| (id.as_str(), *d)).collect();
        assert_eq!(
            got,
            [
                ("self-parent", 0),
                ("loose", 0),
                ("epic", 0),
                ("child-p0", 1),
                ("grandchild", 2),
                ("child-p3", 1),
                ("orphan", 0),
                ("cycle-a", 0),
                ("cycle-b", 1),
            ]
        );
        assert_eq!(app.ids_in("open").len(), 9);
    }

    #[test]
    fn kanban_stays_in_priority_order() {
        let mut app = App::new(Mode::Dock, Scope::Repo);
        app.list_indent = 2;
        app.beads = vec![
            bead("child", 0, Some("epic")),
            bead("epic", 2, None),
            bead("loose", 1, None),
        ];
        app.view = View::List;
        assert_eq!(app.ids_in("open"), ["loose", "epic", "child"]);
        app.view = View::Kanban;
        assert_eq!(app.ids_in("open"), ["child", "loose", "epic"]);
    }

    #[test]
    fn zero_indent_keeps_the_flat_priority_order() {
        let mut app = App::new(Mode::Dock, Scope::Repo);
        app.list_indent = 0;
        app.beads = vec![
            bead("child", 0, Some("epic")),
            bead("epic", 2, None),
            bead("loose", 1, None),
        ];
        assert_eq!(
            app.tree_in("open"),
            [("child".into(), 0), ("loose".into(), 0), ("epic".into(), 0)]
        );
    }
}
