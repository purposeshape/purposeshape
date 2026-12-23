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

#[cfg(test)]
mod tests {
    use reify_core::DimensionVector;
    use reify_eval_instances::{Class, DrawnAnswer, ExportedAnswer, HostAnswer, PlacementAnswer};
    use reify_ir::{GeometryDescription, Value};

    use super::{ExpectedDrawn, display_mismatch, export_set_mismatch};

    /// The placement `x` metres along the x axis, the value
    /// `transform3(orient_identity(), vec3(x, 0mm, 0mm))` gives.
    fn along_x(x: f64) -> Value {
        Value::Transform {
            rotation: Box::new(Value::Orientation {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            translation: Box::new(Value::Vector(vec![
                Value::length(x),
                Value::length(0.0),
                Value::length(0.0),
            ])),
        }
    }

    /// The description of a cube of side `si` metres, `box(<v>, <v>, <v>)`.
    fn cube(si: f64) -> GeometryDescription {
        let side = Value::Scalar {
            si_value: si,
            dimension: DimensionVector::LENGTH,
        };
        GeometryDescription::operation("box", vec![side.clone(), side.clone(), side])
            .expect("a box of three lengths")
    }

    fn body(name: &str, hidden: bool) -> DrawnAnswer {
        DrawnAnswer::Body {
            name: name.to_string(),
            hidden,
        }
    }

    fn sub(name: &str, hidden: bool, at: PlacementAnswer) -> DrawnAnswer {
        DrawnAnswer::Sub {
            name: name.to_string(),
            hidden,
            at,
        }
    }

    /// A `display` row: a body `own`, an aux body `helper`, a sub `a`
    /// placed 50 mm along x, and an unplaced aux sub `c`.
    fn row() -> Vec<ExpectedDrawn> {
        vec![
            ExpectedDrawn::Body {
                name: "own".to_string(),
                hidden: false,
            },
            ExpectedDrawn::Body {
                name: "helper".to_string(),
                hidden: true,
            },
            ExpectedDrawn::Sub {
                name: "a".to_string(),
                hidden: false,
                at: Some(along_x(0.05).to_string()),
            },
            ExpectedDrawn::Sub {
                name: "c".to_string(),
                hidden: true,
                at: None,
            },
        ]
    }

    /// The list that meets [`row`], item for item.
    fn met() -> Vec<DrawnAnswer> {
        vec![
            body("own", false),
            body("helper", true),
            sub("a", false, PlacementAnswer::At(along_x(0.05))),
            sub("c", true, PlacementAnswer::Unplaced),
        ]
    }

    /// [`met`] with its item `index` replaced by `item`.
    fn met_but(index: usize, item: DrawnAnswer) -> Vec<DrawnAnswer> {
        let mut items = met();
        items[index] = item;
        items
    }

    #[test]
    fn a_display_row_is_met_by_its_items_in_order() {
        assert_eq!(
            display_mismatch(&row(), &HostAnswer::DisplayList(met())),
            None
        );
    }

    /// Each item is compared by its kind, name and mark, and a sub by its
    /// placement, and the list by its length and order.
    #[test]
    fn a_display_row_is_missed_by_any_other_item_or_list() {
        let mut reordered = met();
        reordered.swap(0, 1);
        let mut extra = met();
        extra.push(body("more", false));
        let mut missing = met();
        missing.pop();
        for (what, answered) in [
            ("a body's mark", met_but(1, body("helper", false))),
            ("a body's name", met_but(0, body("other", false))),
            (
                "a sub's mark",
                met_but(2, sub("a", true, PlacementAnswer::At(along_x(0.05)))),
            ),
            (
                "a sub's name",
                met_but(2, sub("b", false, PlacementAnswer::At(along_x(0.05)))),
            ),
            (
                "another placement",
                met_but(2, sub("a", false, PlacementAnswer::At(along_x(0.06)))),
            ),
            (
                "an unplaced sub where the row writes `at`",
                met_but(2, sub("a", false, PlacementAnswer::Unplaced)),
            ),
            (
                "an undefined placement where the row writes `at`",
                met_but(2, sub("a", false, PlacementAnswer::Undefined(Class::Other))),
            ),
            (
                "a placed sub where the row writes no `at`",
                met_but(3, sub("c", true, PlacementAnswer::At(along_x(0.05)))),
            ),
            (
                "an undefined placement where the row writes no `at`",
                met_but(3, sub("c", true, PlacementAnswer::Undefined(Class::Other))),
            ),
            (
                "a sub where the row writes a body",
                met_but(0, sub("own", false, PlacementAnswer::Unplaced)),
            ),
            (
                "a body where the row writes a sub",
                met_but(3, body("c", true)),
            ),
            ("another order", reordered),
            ("an extra item", extra),
            ("a missing item", missing),
            ("no item", Vec::new()),
        ] {
            assert!(
                display_mismatch(&row(), &HostAnswer::DisplayList(answered.clone())).is_some(),
                "{what} misses the row: {answered:?}"
            );
        }
    }

    /// A miss names the row's list and the answered one, each item as a
    /// row writes it.
    #[test]
    fn a_display_miss_names_both_lists() {
        let missed = display_mismatch(
            &row(),
            &HostAnswer::DisplayList(met_but(1, body("helper", false))),
        )
        .expect("an item of another mark misses the row");
        assert!(
            missed.contains(r#"{ body = "helper", hidden = true }"#)
                && missed.contains(r#"{ body = "helper" }"#),
            "the mismatch must name both items, got: {missed}"
        );
    }

    #[test]
    fn a_display_row_is_missed_by_an_answer_that_is_no_display_list() {
        for answer in [
            HostAnswer::ExportSet(Vec::new()),
            HostAnswer::Bodies(vec!["own".to_string(), "helper".to_string()]),
            HostAnswer::Present,
        ] {
            let missed = display_mismatch(&row(), &answer)
                .unwrap_or_else(|| panic!("{answer:?} misses a display row"));
            assert!(
                missed.contains(r#"{ body = "own" }"#),
                "the mismatch must name the row's list, got: {missed}"
            );
        }
    }

    /// An `export_set` row: the printed descriptions of two cubes, in
    /// order.
    fn written_set() -> Vec<String> {
        vec![cube(0.001).to_string(), cube(0.002).to_string()]
    }

    fn shapes(sides: &[f64]) -> Vec<ExportedAnswer> {
        sides
            .iter()
            .map(|side| ExportedAnswer::Shape(cube(*side)))
            .collect()
    }

    #[test]
    fn an_export_set_row_is_met_by_those_descriptions_in_order() {
        assert_eq!(
            export_set_mismatch(
                &written_set(),
                &HostAnswer::ExportSet(shapes(&[0.001, 0.002]))
            ),
            None
        );
        assert_eq!(
            export_set_mismatch(&[], &HostAnswer::ExportSet(Vec::new())),
            None
        );
    }

    /// An undefined entry meets no text, so a set that answers undefined
    /// where the row writes a shape, or where it writes nothing, misses.
    #[test]
    fn an_export_set_row_is_missed_by_any_other_set() {
        for (what, answered) in [
            ("another order", shapes(&[0.002, 0.001])),
            ("another description", shapes(&[0.001, 0.003])),
            ("a missing entry", shapes(&[0.001])),
            ("an extra entry", shapes(&[0.001, 0.002, 0.003])),
            (
                "an undefined entry where the row writes a shape",
                vec![
                    ExportedAnswer::Shape(cube(0.001)),
                    ExportedAnswer::Undefined(Class::Other),
                ],
            ),
            ("no entry", Vec::new()),
        ] {
            assert!(
                export_set_mismatch(&written_set(), &HostAnswer::ExportSet(answered.clone()))
                    .is_some(),
                "{what} misses the row: {answered:?}"
            );
        }
        let undefined = HostAnswer::ExportSet(vec![ExportedAnswer::Undefined(Class::Other)]);
        let missed =
            export_set_mismatch(&[], &undefined).expect("an undefined entry misses an empty row");
        assert!(
            missed.contains("undefined"),
            "the mismatch must name the undefined entry, got: {missed}"
        );
    }

    #[test]
    fn an_export_set_row_is_missed_by_an_answer_that_is_no_export_set() {
        for answer in [
            HostAnswer::DisplayList(Vec::new()),
            HostAnswer::Value(Value::Geometry(cube(0.001))),
            HostAnswer::Present,
        ] {
            let missed = export_set_mismatch(&written_set(), &answer)
                .unwrap_or_else(|| panic!("{answer:?} misses an export set row"));
            assert!(
                missed.contains(&format!("{:?}", cube(0.001).to_string())),
                "the mismatch must name the row's set, got: {missed}"
            );
        }
    }
}
