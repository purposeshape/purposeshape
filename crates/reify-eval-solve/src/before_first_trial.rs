//! What a solve reads before its first trial (docs/prds/solve-on-the-core.md
//! section 5.5 step 1): after its first trial the core refuses a plain
//! read, so everything a ruling says is read "before the first trial" is
//! read here, through the instance crate's `before_trial` seam. In order:
//! what the group is given (decision D6; specification 1, "Given", and
//! Part 5 point 11: per group); each unknown's presence (a guard that does
//! not hold leaves it out; an undefined one gives it no decision, with
//! that reason and where the guard's cause starts, in no part; a failed
//! one blocks the solve); and the group's links, each with its presence,
//! from the instance crate's `group_links`, which reads the guards of the
//! links no unknown of the group can affect, an absent link splitting the
//! group into parts. A failure among these reads blocks the solve, naming
//! what failed.

use reify_eval_core::Cx;
use reify_eval_instances::before_trial::{self, OwnProblem, OwnUnknown, Presence, ReadFailed};
use reify_eval_instances::group_links::{self, GroupLink};
use reify_eval_instances::{Reason, UnknownName};

/// What the reads before the first trial found for a group.
#[derive(Debug, Clone)]
pub(crate) struct Before {
    /// The group's own unknowns, in its order: each part's.
    pub(crate) own: Vec<UnknownName>,
    /// Each unknown whose presence is undetermined, with that reason: in no
    /// part, but supposed in each trial as not assigned.
    pub(crate) undetermined: Vec<(UnknownName, Reason)>,
    /// The group's links, each with the unknowns it ties and whether it
    /// is there: one read absent ties nothing.
    pub(crate) links: Vec<GroupLink>,
}

/// The reads before the first trial of `group`, an ordered list of
/// `problem`'s unknowns.
pub(crate) async fn read(
    cx: &Cx,
    problem: &OwnProblem,
    group: &[UnknownName],
) -> Result<Before, ReadFailed> {
    before_trial::given_to(cx, problem, group).await?;
    let mut before = Before {
        own: Vec::new(),
        undetermined: Vec::new(),
        links: Vec::new(),
    };
    for name in group {
        let unknown = own_unknown(problem, name);
        match before_trial::presence(cx, unknown).await {
            Presence::Own => before.own.push(name.clone()),
            Presence::NotOwn => {}
            Presence::Undetermined {
                guard,
                class,
                cause,
            } => before.undetermined.push((
                name.clone(),
                Reason::PresenceUndetermined {
                    guard,
                    class,
                    cause,
                },
            )),
            Presence::Failed(failed) => return Err(failed),
        }
    }
    before.links = group_links::read(cx, problem, group).await?;
    Ok(before)
}

/// The unknown `name` of `problem`, which a group of that problem lists,
/// as do its parts.
///
/// # Panics
///
/// Where `problem` has no unknown `name`: the planning node's group and
/// the problem the solve read disagree, a defect of the planning node,
/// not of a trial.
pub(crate) fn own_unknown<'p>(problem: &'p OwnProblem, name: &UnknownName) -> OwnUnknown<'p> {
    problem.own(name).unwrap_or_else(|| {
        panic!(
            "a solve's group lists only its problem's own unknowns, not {name:?}: \
             the planning node's group and the problem disagree"
        )
    })
}
