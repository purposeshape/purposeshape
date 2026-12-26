//! A design as this check walks it, with what it states of each part's
//! flat problem: which constraints are left out and why, and which
//! instances are unentered. A part it states nothing of is whole. The
//! sibling's designs, walked as they are, state nothing and are not held
//! to a statement.

use reify_core::InstancePath;
use reify_eval_instances::flat_problem::NotPlainBecause;

use crate::design::Design;
use crate::program::path;

pub struct Case {
    pub design: Design,
    /// What it states of its parts; none for a design of the sibling's.
    pub stated: Option<Vec<Stated>>,
}

/// What a design states of one part's flat problem.
#[derive(Debug, Clone, Default)]
pub struct Stated {
    /// The part, by its unknowns' slots.
    pub part: Vec<&'static str>,
    pub left_out: Vec<(InstancePath, NotPlainBecause)>,
    pub unentered: Vec<InstancePath>,
}

impl Case {
    /// `design`, stating that every part's flat problem is whole unless a
    /// statement says otherwise.
    pub fn stating(design: Design) -> Self {
        Self {
            design,
            stated: Some(Vec::new()),
        }
    }

    /// `design` as the sibling walks it, stating nothing.
    pub fn unstated(design: Design) -> Self {
        Self {
            design,
            stated: None,
        }
    }

    /// The case stating that the part `part` leaves out the constraint at
    /// `constraint` because `because`.
    pub fn left_out(
        mut self,
        part: &[&'static str],
        constraint: &str,
        because: NotPlainBecause,
    ) -> Self {
        self.statement(part)
            .left_out
            .push((path(constraint), because));
        self
    }

    /// The case stating that the part `part` cannot list the constraints
    /// of the instance at `instance`.
    pub fn unentered(mut self, part: &[&'static str], instance: &str) -> Self {
        self.statement(part).unentered.push(path(instance));
        self
    }

    /// The case over more values for each unknown (`Design::widened`), its
    /// statements unchanged.
    pub fn widened(self) -> Self {
        Self {
            design: self.design.widened(),
            stated: self.stated,
        }
    }

    /// What it states of the part whose slots are `part`, in any order:
    /// whole where it states nothing of it; none for a sibling's design.
    pub fn of_part(&self, part: &[&str]) -> Option<Stated> {
        let stated = self.stated.as_ref()?;
        let found = stated.iter().find(|stated| same_slots(&stated.part, part));
        Some(found.cloned().unwrap_or_else(|| Stated {
            part: Vec::new(),
            ..Stated::default()
        }))
    }

    /// Every part it states something of.
    pub fn stated_parts(&self) -> impl Iterator<Item = &Stated> {
        self.stated.iter().flatten()
    }

    fn statement(&mut self, part: &[&'static str]) -> &mut Stated {
        let stated = self
            .stated
            .as_mut()
            .expect("only a case stating its parts takes a statement");
        let at = match stated.iter().position(|it| same_slots(&it.part, part)) {
            Some(at) => at,
            None => {
                stated.push(Stated {
                    part: part.to_vec(),
                    ..Stated::default()
                });
                stated.len() - 1
            }
        };
        &mut stated[at]
    }
}

/// Whether two lists of slots name the same unknowns, each as often.
pub fn same_slots(one: &[&str], other: &[&str]) -> bool {
    let times = |list: &[&str], slot: &str| list.iter().filter(|it| **it == slot).count();
    one.len() == other.len()
        && one
            .iter()
            .all(|slot| times(one, slot) == times(other, slot))
}
