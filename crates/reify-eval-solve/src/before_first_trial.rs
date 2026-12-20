//! What a solve reads before its first trial (docs/prds/solve-on-the-core.md
//! section 5.5 step 1): after its first trial the core refuses a plain
//! read, so everything a ruling says is read "before the first trial" is
//! read here, through the instance crate's `before_trial` seam. In order:
//! what the group is given (decision D6; specification 1, "Given", and
//! Part 5 point 11: per group); each unknown's presence (a guard that does
//! not hold leaves it out; an undefined one gives it no decision, with
//! that reason, in no part; a failed one blocks the solve); and the guards
//! of the links no unknown of the group can affect, an absent link
//! splitting the group into parts. A failure among these reads blocks the
//! solve, naming what failed.

use reify_eval_core::Cx;
use reify_eval_instances::before_trial::{self, LinkPresence, OwnProblem, Presence, ReadFailed};
use reify_eval_instances::{ConstraintName, Reason, UnknownName};

/// What the reads before the first trial found for a group.
#[derive(Debug, Clone)]
pub(crate) struct Before {
    /// The group's own unknowns, in its order: each part's.
    pub(crate) own: Vec<UnknownName>,
    /// Each unknown whose presence is undetermined, with that reason: in no
    /// part, but supposed in each trial as not assigned.
    pub(crate) undetermined: Vec<(UnknownName, Reason)>,
    /// Each link read absent, which ties nothing.
    pub(crate) absent_links: Vec<ConstraintName>,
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
        absent_links: Vec::new(),
    };
    for name in group {
        let unknown = problem
            .unknowns()
            .find(|unknown| unknown.name() == *name)
            .expect("a group lists its problem's own unknowns");
        match before_trial::presence(cx, unknown).await {
            Presence::Own => before.own.push(name.clone()),
            Presence::NotOwn => {}
            Presence::Undetermined { guard, class } => before
                .undetermined
                .push((name.clone(), Reason::PresenceUndetermined { guard, class })),
            Presence::Failed(failed) => return Err(failed),
        }
    }
    for (link, presence) in before_trial::link_presence(cx, problem, group).await? {
        if presence == LinkPresence::Absent {
            before.absent_links.push(link);
        }
    }
    Ok(before)
}
