//! Whether a `hint` row is met (docs/prds/solve-on-the-core.md D20 and 5.8;
//! shared rule 9: the leaf that builds an answer writes its comparison; leaf
//! ψ₅ #12089): by what the host hints of the constraint at the row's path
//! (`Host::hint`), the same unknowns as a set, each as a path from the
//! row's root, with the line that would claim it and, where the row names
//! it, the definition that decides it. A row of no item is met by no hint.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{DemandError, HintAnswer, HintedUnknown};
use reify_eval_source::Claim;

use crate::objective_forms::HintItem;

/// How `answer`, the host's for the constraint at `path`, misses a row of
/// `items`; none where it meets it.
pub fn hint_mismatch(
    path: &InstancePath,
    items: &[HintItem],
    answer: &Result<Option<HintAnswer>, DemandError>,
) -> Option<String> {
    let hinted = match answer {
        Ok(hint) => hint.iter().flat_map(|hint| &hint.unknowns).collect(),
        Err(error) => return Some(format!("its hint could not be asked: {error}")),
    };
    let hinted: Vec<&HintedUnknown> = hinted;
    let every_item = items
        .iter()
        .all(|item| hinted.iter().any(|unknown| meets(path, item, unknown)));
    let every_unknown = hinted
        .iter()
        .all(|unknown| items.iter().any(|item| meets(path, item, unknown)));
    (items.len() != hinted.len() || !every_item || !every_unknown).then(|| {
        let expected: Vec<String> = items.iter().map(|item| item_text(item)).collect();
        let hinted: Vec<String> = hinted.iter().map(|held| hinted_text(path, held)).collect();
        format!("its hint is {}, not {}", list(&hinted), list(&expected))
    })
}

fn meets(path: &InstancePath, item: &HintItem, unknown: &HintedUnknown) -> bool {
    let decided_in = unknown.decided_in.name().as_str();
    below_root(path, &unknown.at) == item.unknown
        && item
            .decided_in
            .as_deref()
            .is_none_or(|named| named == decided_in)
        && unknown.claim == Claim::Line(item.claim_line.clone())
}

fn below_root(path: &InstancePath, steps: &[PathStep]) -> InstancePath {
    InstancePath::from_steps(path.root().clone(), steps.to_vec())
        .unwrap_or_else(|error| panic!("an unknown's place is a path: {error}"))
}

fn item_text(item: &HintItem) -> String {
    let decided_in = item.decided_in.as_ref();
    let decided_in = decided_in.map_or_else(String::new, |name| format!(" decided in `{name}`"));
    format!("`{}`{decided_in}: `{}`", item.unknown, item.claim_line)
}

fn hinted_text(path: &InstancePath, unknown: &HintedUnknown) -> String {
    let claim = match &unknown.claim {
        Claim::Line(line) => format!("`{line}`"),
        Claim::None(why) => format!("no line, since {why}"),
    };
    format!(
        "`{}` decided in `{}`: {claim}",
        below_root(path, &unknown.at),
        unknown.decided_in.name().as_str()
    )
}

fn list(texts: &[String]) -> String {
    if texts.is_empty() {
        "none".to_string()
    } else {
        texts.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario_builders::{in_entry, path};

    const LINE: &str = "sub a : Wall { t = auto }";

    fn item(unknown: &str, decided_in: Option<&str>, line: &str) -> HintItem {
        HintItem {
            unknown: path(unknown),
            decided_in: decided_in.map(str::to_string),
            claim_line: line.to_string(),
        }
    }

    fn hint(unknowns: &[(&str, &str, &str)]) -> Result<Option<HintAnswer>, DemandError> {
        let unknowns = unknowns.iter().map(|(at, decided_in, line)| HintedUnknown {
            at: path(at).steps().to_vec(),
            decided_in: in_entry(decided_in),
            claim: Claim::Line(line.to_string()),
        });
        Ok(Some(HintAnswer {
            unknowns: unknowns.collect(),
        }))
    }

    fn mismatch(
        items: &[HintItem],
        answer: &Result<Option<HintAnswer>, DemandError>,
    ) -> Option<String> {
        hint_mismatch(&path("Asm/constraint[0]"), items, answer)
    }

    #[test]
    fn a_hint_row_is_met_by_the_same_unknowns_as_a_set() {
        let both = [
            item("Asm.b.t", None, LINE),
            item("Asm.a.t", Some("Wall"), LINE),
        ];
        let answer = hint(&[("Asm.a.t", "Wall", LINE), ("Asm.b.t", "Wall", LINE)]);
        assert_eq!(mismatch(&both, &answer), None);
    }

    /// One more, one fewer, another line and another definition each miss,
    /// naming both sides.
    #[test]
    fn a_hint_row_is_missed_by_any_other_hint() {
        let row = [item("Asm.a.t", Some("Wall"), LINE)];
        for (answer, shown) in [
            (
                hint(&[("Asm.a.t", "Wall", LINE), ("Asm.b.t", "Wall", LINE)]),
                "Asm.b.t",
            ),
            (Ok(None), "its hint is none"),
            (
                hint(&[("Asm.a.t", "Wall", "sub a : Wall { u = auto }")]),
                "u = auto",
            ),
            (hint(&[("Asm.a.t", "Plate", LINE)]), "Plate"),
        ] {
            let missed = mismatch(&row, &answer).expect("another hint misses the row");
            assert!(missed.contains(shown), "{missed}");
            assert!(
                missed.contains("not `Asm.a.t` decided in `Wall`"),
                "{missed}"
            );
        }
    }

    #[test]
    fn a_row_of_no_item_is_met_by_no_hint_alone() {
        assert_eq!(mismatch(&[], &Ok(None)), None);
        let missed = mismatch(&[], &hint(&[("Asm.a.t", "Wall", LINE)]));
        assert!(missed.is_some_and(|missed| missed.contains("not none")));
    }
}
