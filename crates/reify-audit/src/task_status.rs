//! A task's status, parsed once where the corpus or the status census is
//! loaded, and the classifications the detectors read from it.
//!
//! [`TaskStatus`] has one variant per Taskmaster spelling. Any other text,
//! including a missing status (read as `""`), is [`TaskStatus::Unknown`],
//! which keeps the raw text: [`Display`](std::fmt::Display) and serde print it
//! back unchanged, so a fingerprint that embeds `status={s}` does not move.
//!
//! The three classifications are the only questions a detector asks of a
//! status, and `Unknown` answers `false` to each. Each lane keeps its own
//! fail-safe reading of that answer (a census lane treats a task that is not
//! terminal as live, for instance), and the run reports every unknown status
//! once per source through [`unknown_status_diagnostic`], so an unrecognised
//! spelling is loud rather than silently classified.
//!
//! A leaf: it imports nothing from the crate.

use serde::{Deserialize, Serialize};

/// A task's status. See the module doc.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum TaskStatus {
    Pending,
    InProgress,
    Review,
    Blocked,
    Deferred,
    Done,
    Cancelled,
    /// Any other text, kept verbatim. `""` means the status was missing.
    Unknown(String),
}

impl TaskStatus {
    /// Parse a Taskmaster status spelling. Total: anything that is not one of
    /// the seven spellings is [`TaskStatus::Unknown`].
    pub fn parse(raw: &str) -> Self {
        match raw {
            "pending" => Self::Pending,
            "in-progress" => Self::InProgress,
            "review" => Self::Review,
            "blocked" => Self::Blocked,
            "deferred" => Self::Deferred,
            "done" => Self::Done,
            "cancelled" => Self::Cancelled,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// The raw status text: the Taskmaster spelling, or an unknown status's
    /// own text.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in-progress",
            Self::Review => "review",
            Self::Blocked => "blocked",
            Self::Deferred => "deferred",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
            Self::Unknown(raw) => raw,
        }
    }

    /// `true` only for [`TaskStatus::Done`].
    pub fn is_done(&self) -> bool {
        matches!(self, Self::Done)
    }

    /// `true` only for a status that can no longer land: done or cancelled.
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Done | Self::Cancelled)
    }

    /// `true` only for a task queued or being worked: pending, in-progress or
    /// review. Blocked and deferred tasks are not in flight.
    pub fn is_in_flight(&self) -> bool {
        matches!(self, Self::Pending | Self::InProgress | Self::Review)
    }
}

impl From<&str> for TaskStatus {
    fn from(raw: &str) -> Self {
        Self::parse(raw)
    }
}

impl From<String> for TaskStatus {
    fn from(raw: String) -> Self {
        match Self::parse(&raw) {
            Self::Unknown(_) => Self::Unknown(raw),
            known => known,
        }
    }
}

impl From<TaskStatus> for String {
    fn from(status: TaskStatus) -> Self {
        match status {
            TaskStatus::Unknown(raw) => raw,
            known => known.as_str().to_string(),
        }
    }
}

impl std::fmt::Display for TaskStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The one stderr line reporting every unknown status among `rows`, a source's
/// `(task id, status)` pairs, or `None` when every status is known.
///
/// `label` names the source (the task corpus, or the status census). The line
/// names the count and each offending id with its raw value, a missing status
/// shown as missing, ordered by id so the line is stable.
pub fn unknown_status_diagnostic<'a, I>(label: &str, rows: I) -> Option<String>
where
    I: IntoIterator<Item = (&'a str, &'a TaskStatus)>,
{
    let mut unknown: Vec<(&str, &str)> = rows
        .into_iter()
        .filter_map(|(id, status)| match status {
            TaskStatus::Unknown(raw) => Some((id, raw.as_str())),
            _ => None,
        })
        .collect();
    if unknown.is_empty() {
        return None;
    }
    unknown.sort_unstable();
    let named: Vec<String> = unknown
        .iter()
        .map(|(id, raw)| {
            if raw.is_empty() {
                format!("#{id} (missing)")
            } else {
                format!("#{id} {raw:?}")
            }
        })
        .collect();
    Some(format!(
        "reify-audit: {label}: {} task(s) carry an unrecognised status, read as \
         neither done, terminal nor in flight: {}",
        unknown.len(),
        named.join(", ")
    ))
}
