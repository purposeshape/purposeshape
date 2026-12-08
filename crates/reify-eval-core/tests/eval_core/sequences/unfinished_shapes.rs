//! The census of inheriting from a snapshot whose work was unfinished
//! (contract 4.4, leaf ξ₁), from what the session knew when the first
//! request on a snapshot inherited: what each live request on the snapshot
//! edited from had demanded and been told by then, whether that one was the
//! first request there and itself inherited, whether the core had taken a
//! turn since it was opened, and whether the edit came from the latest
//! snapshot. A demand there not yet answered keeps nothing, and nothing
//! answered there afterwards is served in the new snapshot. A source whose
//! own inheriting request is unfinished, with no turn taken since it was
//! opened, is still confirming what it inherited, since a walk goes on
//! only in a turn, and the new snapshot starts from what was outstanding
//! there as well as from its own edit.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::Path;

use super::design::ModelPath;
use super::reach::Shape;

/// A live request on the snapshot edited from, as the session saw it when
/// the new request was made.
pub struct LiveThere<'a> {
    /// The paths it demanded, each with the model path it was asked as.
    pub demanded: &'a BTreeMap<Path, ModelPath>,
    /// The paths it had been told.
    pub told: &'a BTreeSet<Path>,
    /// Whether it was the first request on its snapshot and inherited.
    pub inherited: bool,
    /// Whether the core has taken a turn since it was opened.
    pub turned_since_opened: bool,
}

impl LiveThere<'_> {
    /// The model paths it demanded and had not been told.
    fn unanswered(&self) -> BTreeSet<&ModelPath> {
        let demanded = self.demanded.iter();
        let unanswered = demanded.filter(|(path, _)| !self.told.contains(*path));
        unanswered.map(|(_, model)| model).collect()
    }
}

/// The shapes reached by the first request on a snapshot, demanding
/// `demanded`, which inherited from the snapshot the requests `there` are
/// live on; `from_latest` when the edit that made its snapshot came from
/// the latest one.
pub fn shapes<'a>(
    there: impl IntoIterator<Item = LiveThere<'a>>,
    demanded: &[ModelPath],
    from_latest: bool,
) -> BTreeSet<Shape> {
    let mut reached = BTreeSet::new();
    for live in there {
        let unanswered = live.unanswered();
        if live.inherited && !live.turned_since_opened && !unanswered.is_empty() {
            reached.insert(Shape::InheritedFromUnfinishedInheritance);
        }
        if demanded.iter().any(|path| unanswered.contains(path)) {
            reached.insert(Shape::InheritedWhileUnanswered);
            if !from_latest {
                reached.insert(Shape::InheritedWhileUnansweredOffLatest);
            }
        }
    }
    reached
}

mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use reify_eval_core::Path;

    use super::super::design::{ModelPath, path};
    use super::super::reach::Shape;
    use super::{LiveThere, shapes};

    /// A request there that demanded a and b and was told `told`.
    struct Asked {
        demanded: BTreeMap<Path, ModelPath>,
        told: BTreeSet<Path>,
    }

    fn asked(told: &[&str]) -> Asked {
        let demanded = ["a", "b"].map(|name| (path(name, []).to_core(), path(name, [])));
        let told = told.iter().map(|name| path(name, []).to_core());
        Asked {
            demanded: demanded.into_iter().collect(),
            told: told.collect(),
        }
    }

    fn live(asked: &Asked, inherited: bool, turned_since_opened: bool) -> LiveThere<'_> {
        LiveThere {
            demanded: &asked.demanded,
            told: &asked.told,
            inherited,
            turned_since_opened,
        }
    }

    #[test]
    fn a_demand_of_paths_told_there_reaches_no_shape_of_unfinished_work() {
        let told = asked(&["a", "b"]);
        let reached = shapes([live(&told, true, false)], &[path("a", [])], false);
        assert_eq!(reached, BTreeSet::new());
    }

    #[test]
    fn a_demand_of_a_path_unanswered_there_reaches_it_and_off_the_latest_its_preview() {
        let half = asked(&["a"]);
        let demanded = [path("a", []), path("b", [])];
        let from_latest = shapes([live(&half, false, false)], &demanded, true);
        let unanswered = Shape::InheritedWhileUnanswered;
        assert_eq!(from_latest, BTreeSet::from([unanswered]));
        let off_latest = shapes([live(&half, false, false)], &demanded, false);
        let both = [
            Shape::InheritedWhileUnanswered,
            Shape::InheritedWhileUnansweredOffLatest,
        ];
        assert_eq!(off_latest, BTreeSet::from(both));
    }

    #[test]
    fn a_source_whose_own_inheriting_request_is_unanswered_reaches_it_whatever_is_demanded() {
        let none = asked(&[]);
        let reached = shapes([live(&none, true, false)], &[path("c", [])], true);
        let unfinished = Shape::InheritedFromUnfinishedInheritance;
        assert_eq!(reached, BTreeSet::from([unfinished]));
        let not_inherited = shapes([live(&none, false, false)], &[path("c", [])], true);
        assert_eq!(not_inherited, BTreeSet::new());
    }

    /// Once the core has taken a turn, the source's walk may have ended,
    /// its inheriting request still unanswered.
    #[test]
    fn a_turn_since_the_source_s_inheriting_request_was_opened_reaches_no_unfinished_inheritance() {
        let none = asked(&[]);
        let reached = shapes([live(&none, true, true)], &[path("c", [])], true);
        assert_eq!(reached, BTreeSet::new());
    }
}
