//! The runner's rows for an instance's display list and export set
//! (docs/prds/geometry-on-the-core.md 5.8, open question 9 for leaf ι,
//! #12303): `display = [{ body = "<name>" }, { sub = "<name>", at =
//! "<printed transform>" }]`, each item with `hidden = true` where it is
//! written `aux`, and `export_set = ["<printed description>", ..]`, both in
//! order. A sub with no `at` is unplaced. A transform and a description
//! are compared by their printed forms, the printer `description` rows
//! already pin, and an undefined placement or entry meets no text.

use reify_eval_instances::{DrawnAnswer, ExportedAnswer, HostAnswer, PlacementAnswer};
use serde::Deserialize;

/// One item of a `display` row: a body, or a single sub with its placement,
/// each with whether it is listed hidden.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpectedDrawn {
    Body {
        name: String,
        hidden: bool,
    },
    /// `at` is the placement's printed transform; none where the sub is
    /// unplaced.
    Sub {
        name: String,
        hidden: bool,
        at: Option<String>,
    },
}

/// A display item as written: exactly one of `body` and `sub`, `at` only
/// beside `sub`, and `hidden` false where it is not written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawDrawn {
    body: Option<String>,
    sub: Option<String>,
    at: Option<String>,
    #[serde(default)]
    hidden: bool,
}

/// The items of a `display` row, in order, or a refusal naming the first
/// item, counted from 1, that is not one body or one sub.
pub fn drawn_items(written: Vec<RawDrawn>) -> Result<Vec<ExpectedDrawn>, String> {
    written
        .into_iter()
        .enumerate()
        .map(|(index, raw)| {
            let item = index + 1;
            match (raw.body, raw.sub, raw.at) {
                (Some(name), None, None) => Ok(ExpectedDrawn::Body {
                    name,
                    hidden: raw.hidden,
                }),
                (None, Some(name), at) => Ok(ExpectedDrawn::Sub {
                    name,
                    hidden: raw.hidden,
                    at,
                }),
                (Some(_), Some(_), _) => Err(format!(
                    "display item {item} writes both `body` and `sub`: an item is one body or one sub"
                )),
                (None, None, _) => Err(format!(
                    "display item {item} writes neither `body` nor `sub`: an item is one body or \
                     one sub"
                )),
                (Some(_), None, Some(_)) => Err(format!(
                    "display item {item} writes `at` on a body: only a sub is placed"
                )),
            }
        })
        .collect()
}

impl ExpectedDrawn {
    /// Whether `answered` is this item: its kind, name and mark, and for a
    /// sub its placement, an unplaced one where the row writes no `at`.
    fn meets(&self, answered: &DrawnAnswer) -> bool {
        match (self, answered) {
            (
                ExpectedDrawn::Body { name, hidden },
                DrawnAnswer::Body {
                    name: answered_name,
                    hidden: answered_hidden,
                },
            ) => name == answered_name && hidden == answered_hidden,
            (
                ExpectedDrawn::Sub { name, hidden, at },
                DrawnAnswer::Sub {
                    name: answered_name,
                    hidden: answered_hidden,
                    at: placement,
                },
            ) => {
                name == answered_name
                    && hidden == answered_hidden
                    && match (at, placement) {
                        (None, PlacementAnswer::Unplaced) => true,
                        (Some(text), PlacementAnswer::At(value)) => value.to_string() == *text,
                        _ => false,
                    }
            }
            _ => false,
        }
    }
}

/// How `answer` misses a `display` row: another list, in order, or an
/// answer that is no display list.
pub fn display_mismatch(expected: &[ExpectedDrawn], answer: &HostAnswer) -> Option<String> {
    let written = items_text(expected.iter().map(expected_text));
    let HostAnswer::DisplayList(answered) = answer else {
        return Some(format!(
            "expected the display list {written}, got {answer:?}"
        ));
    };
    let met = expected.len() == answered.len()
        && expected
            .iter()
            .zip(answered)
            .all(|(item, answered)| item.meets(answered));
    (!met).then(|| {
        format!(
            "expected the display list {written}, answered {}",
            items_text(answered.iter().map(answered_text))
        )
    })
}

/// How `answer` misses an `export_set` row: another set of printed
/// descriptions, in order, or an answer that is no export set.
pub fn export_set_mismatch(expected: &[String], answer: &HostAnswer) -> Option<String> {
    let written = items_text(expected.iter().map(|text| format!("{text:?}")));
    let HostAnswer::ExportSet(answered) = answer else {
        return Some(format!("expected the export set {written}, got {answer:?}"));
    };
    let met = expected.len() == answered.len()
        && expected
            .iter()
            .zip(answered)
            .all(|(text, entry)| match entry {
                ExportedAnswer::Shape(shape) => shape.to_string() == *text,
                ExportedAnswer::Undefined(_) => false,
            });
    (!met).then(|| {
        let entries = answered.iter().map(|entry| match entry {
            ExportedAnswer::Shape(shape) => format!("{:?}", shape.to_string()),
            ExportedAnswer::Undefined(class) => format!("undefined ({class:?})"),
        });
        format!(
            "expected the export set {written}, answered {}",
            items_text(entries)
        )
    })
}

fn items_text(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(", "))
}

fn expected_text(item: &ExpectedDrawn) -> String {
    match item {
        ExpectedDrawn::Body { name, hidden } => item_text("body", name, *hidden, None),
        ExpectedDrawn::Sub { name, hidden, at } => item_text(
            "sub",
            name,
            *hidden,
            at.as_ref().map(|at| format!("{at:?}")),
        ),
    }
}

fn answered_text(item: &DrawnAnswer) -> String {
    match item {
        DrawnAnswer::Body { name, hidden } => item_text("body", name, *hidden, None),
        DrawnAnswer::Sub { name, hidden, at } => {
            let at = match at {
                PlacementAnswer::Unplaced => None,
                PlacementAnswer::At(value) => Some(format!("{:?}", value.to_string())),
                PlacementAnswer::Undefined(class) => Some(format!("undefined ({class:?})")),
            };
            item_text("sub", name, *hidden, at)
        }
    }
}

/// An item as a row writes it, `hidden` only where it is true.
fn item_text(key: &str, name: &str, hidden: bool, at: Option<String>) -> String {
    let mut text = format!("{{ {key} = {name:?}");
    if let Some(at) = at {
        text.push_str(&format!(", at = {at}"));
    }
    if hidden {
        text.push_str(", hidden = true");
    }
    text.push_str(" }");
    text
}
