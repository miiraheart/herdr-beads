//! Serde types mirroring `bd ... --json` output (bd 1.1.0).
//!
//! `bd list --json` and `bd ready --json` return a flat array of issues.
//! `bd show <id> --json` returns a one-element array whose `dependencies`
//! entries are FULL issue objects (with `id`/`title`), whereas in `list` the
//! `dependencies` entries are edge records (`issue_id`/`depends_on_id`/`type`).
//! Every field is optional-tolerant so both shapes parse.
//! Some fields exist only to be deserialized (schema completeness).
#![allow(dead_code)]

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Dependency {
    // edge form (list)
    #[serde(default)]
    pub issue_id: Option<String>,
    #[serde(default)]
    pub depends_on_id: Option<String>,
    #[serde(rename = "type", alias = "dependency_type", default)]
    pub dep_type: Option<String>,
    // expanded form (show): a full issue
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

impl Dependency {
    /// The id of the other bead this edge points at, whichever shape we got.
    pub fn other_id(&self) -> Option<&str> {
        self.depends_on_id.as_deref().or(self.id.as_deref())
    }

    pub fn label(&self) -> String {
        match (
            self.other_id(),
            self.title.as_deref(),
            self.dep_type.as_deref(),
        ) {
            (Some(id), Some(t), Some(k)) => format!("{k}: {id} - {t}"),
            (Some(id), Some(t), None) => format!("{id} - {t}"),
            (Some(id), None, Some(k)) => format!("{k}: {id}"),
            (Some(id), None, None) => id.to_string(),
            _ => "(dependency)".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Comment {
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Bead {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub priority: u8,
    #[serde(rename = "issue_type", default)]
    pub issue_type: String,
    #[serde(default)]
    pub owner: Option<String>,
    /// Who the bead is assigned to (`owner` is who created it).
    #[serde(rename = "assignee", default)]
    pub assigned: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    #[serde(default)]
    pub dependency_count: u32,
    #[serde(default)]
    pub dependent_count: u32,
    #[serde(default)]
    pub comment_count: u32,
    /// Only on beads loaded for the detail pane (see `bd::load_comments`).
    #[serde(default)]
    pub comments: Vec<Comment>,
    /// Why the comments could not be loaded.
    #[serde(skip)]
    pub comments_error: Option<String>,
    /// Blocked by another bead, directly or through a parent. Comes from
    /// `bd blocked` on load and from events after that; bd omits it when false.
    #[serde(default)]
    pub is_blocked: bool,
    /// The beads blocking this one, as last reported by `bd blocked`.
    #[serde(default)]
    pub blocked_by: Vec<String>,
}

fn default_status() -> String {
    "open".to_string()
}

impl Bead {
    /// Short assignee (local-part of the owner email, or "-").
    pub fn assignee(&self) -> &str {
        match &self.owner {
            Some(o) if !o.is_empty() => o.split('@').next().unwrap_or(o),
            _ => "-",
        }
    }

    /// Whether `comments` no longer matches the count, so it has to be loaded.
    pub fn comments_stale(&self) -> bool {
        self.comments_error.is_none() && self.comments.len() != self.comment_count as usize
    }

    pub fn is_closed(&self) -> bool {
        matches!(self.status.as_str(), "closed")
    }

    /// The blocking edges only (dependencies of kind blocks / depends-on).
    pub fn blocking_deps(&self) -> impl Iterator<Item = &Dependency> {
        self.dependencies.iter().filter(|d| {
            d.dep_type
                .as_deref()
                .map(|t| t == "blocks" || t == "depends-on" || t == "hard")
                .unwrap_or(true)
        })
    }

    /// A single-line search haystack.
    pub fn haystack(&self) -> String {
        format!(
            "{} {} {} {} {}",
            self.id, self.title, self.description, self.issue_type, self.status
        )
        .to_lowercase()
    }
}
