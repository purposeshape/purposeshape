//! The two checks that ask a fresh core for the answers a session was told
//! (PRD 5.5): check 2, in the session's order, and the order check, latest
//! first. Here is what each is handed of the session core's store, how it
//! asks, and how it reports the first answer that differs. The session says
//! which of its answers a store can carry (`Carried`), builds the cores and
//! counts what the checks reached.

use reify_eval_core::{Core, Input, InputKey, Kind, Path, RequestError, Store, StoredResult};
use reify_eval_kind_checks::{
    Answered, At, FreshMismatch, OnePerRequest, Order, fresh_check, order_check,
};

use super::design::ModelPath;
use super::mismatch::Mismatch;
use super::reach::Shape;
use super::seen::Seen;
use crate::toy;
use crate::warm;

/// Which check asks a fresh core. Each is asked for the session's answers a
/// store can carry (`Carried`).
#[derive(Clone, Copy)]
pub enum FreshCheck {
    /// Check 2: handed the session core's results not claimed deterministic
    /// (PRD 5.5 check 2) and asked in the session's order, so its answers
    /// are those of an evaluation handed the results the session's run gave.
    ///
    /// Such an evaluation is of one snapshot, and this core is asked for
    /// them all, one path at a time. So it starts a warm run from the answer
    /// it gave there on another snapshot, where the session may have started
    /// both runs before either answered, each given nothing, and filed each
    /// as the cold, deterministic result it is. Where requests on two
    /// snapshots waited at once, the core is therefore handed every result
    /// of the warm kinds, whatever it claims, as the order check's always
    /// is. The debug mode's re-runs hold such a claim to a cold run, and
    /// check 1 holds the answer to its kind's tolerance.
    Selection,
    /// The order check: asked latest first, and handed only the session
    /// core's results of the kinds that start from what was there last time,
    /// warm nodes' and warm-started solves', claimed deterministic or not.
    /// Such a result depends on what was there before it, so a core asked in
    /// another order would make others by design (contract 5.7), even where
    /// the session's run was given nothing and ran cold, the first at its
    /// path, which a core asked latest first would start from a later
    /// answer. It is handed no other result, and no shape, which would hold
    /// a box in a kernel world its own never issued.
    Order,
}

/// The session's first answers, split by what a store can carry. An answer
/// worked out from an answer no store holds
/// (`filed_nowhere::worked_out_from_an_answer_in_no_store`) is carried to
/// no other core, so a fresh core works it out itself (contract 6, "When
/// nothing is filed"; contract 11, as Leo's ruling of 2026-12-17 on
/// esc-11997-3 states it): both checks leave it out, whatever it claims. A
/// warm-started solve's first answer, made with nothing there last time,
/// claims determinism, yet a core asked latest first, holding no record of
/// it, starts it from a later answer.
pub struct Carried {
    /// The answers a fresh core is asked for, in the session's order.
    pub compared: Vec<Answered<At, Seen>>,
    /// The answers left out.
    pub left_out: Vec<At>,
    /// How many of `compared` are at a warm-started solve: its run is
    /// filed.
    pub warm_solves: u64,
}

/// What a check hands its fresh core of the session core's results.
#[derive(Default)]
pub struct Handed {
    pub store: Store,
    /// How many are of a warm kind and claimed deterministic, handed by
    /// check 2.
    pub cold_warm: u64,
    /// How many not claimed deterministic check 2 hands of the shapes.
    pub shapes: u64,
    /// The same, of the solves.
    pub solves: u64,
    /// The same, of the warm nodes.
    pub warm: u64,
}

impl FreshCheck {
    /// The shape counting an answer this check left out.
    pub fn left_out(self) -> Shape {
        match self {
            FreshCheck::Selection => Shape::FreshCheckLeftOutFiledNowhere,
            FreshCheck::Order => Shape::OrderCheckLeftOutFiledNowhere,
        }
    }

    /// What this check hands its core of the results of `session`, the
    /// session's core; `two_snapshots_at_once` says whether requests on two
    /// snapshots ever waited on it at once.
    pub fn handed(self, session: &Core, two_snapshots_at_once: bool) -> Handed {
        let mut handed = Handed::default();
        handed.store = match self {
            FreshCheck::Selection => session.selected_store(|result| {
                let kept = !result.deterministic();
                let cold = two_snapshots_at_once && !kept && is_of_a_warm_kind(result);
                handed.cold_warm += u64::from(cold);
                handed.shapes += u64::from(kept && result.kind() == toy::NondetShape::ID);
                handed.solves += u64::from(kept && result.kind() == toy::Solve::ID);
                handed.warm += u64::from(kept && result.kind() == warm::Warm::ID);
                kept || cold
            }),
            FreshCheck::Order => session.selected_store(is_of_a_warm_kind),
        };
        handed
    }

    /// Asks `core`, built on what this check hands it (`handed`), for each
    /// answer `carried` says to compare, on the snapshots whose inputs are
    /// `snapshots`; how many it compared, or the first that differs, at the
    /// path `model_path` gives for the core's.
    pub fn ask(
        self,
        core: Core,
        snapshots: impl IntoIterator<Item = Vec<(InputKey, Input)>>,
        carried: &Carried,
        model_path: impl Fn(&Path) -> ModelPath,
    ) -> Result<usize, Mismatch> {
        let mut fresh = OnePerRequest::new(core, snapshots);
        let ask = |at: &At| fresh.ask(at).map(Seen::of_answer);
        let found = match self {
            FreshCheck::Selection => fresh_check(&carried.compared, Order::AsAnswered, ask),
            FreshCheck::Order => order_check(&carried.compared, ask),
        };
        let compared = found.map_err(|mismatches| {
            let first = mismatches.into_iter().next();
            self.mismatch(first.expect("a failed check found a mismatch"), model_path)
        })?;
        fresh.finish();
        Ok(compared)
    }

    /// `mismatch`, found by this check, at the path `model_path` gives for
    /// the core's.
    fn mismatch(
        self,
        mismatch: FreshMismatch<At, Seen, Option<RequestError>>,
        model_path: impl Fn(&Path) -> ModelPath,
    ) -> Mismatch {
        match mismatch {
            FreshMismatch::Differs {
                at: At { snapshot, path },
                session,
                fresh,
            } => {
                let (path, session, fresh) =
                    (model_path(&path), Box::new(session), Box::new(fresh));
                match self {
                    FreshCheck::Selection => Mismatch::Fresh {
                        snapshot,
                        path,
                        session,
                        fresh,
                    },
                    FreshCheck::Order => Mismatch::Order {
                        snapshot,
                        path,
                        session,
                        fresh,
                    },
                }
            }
            FreshMismatch::Unanswered {
                at: At { snapshot, path },
                why: ended,
            } => {
                let path = model_path(&path);
                match self {
                    FreshCheck::Selection => Mismatch::FreshUnanswered {
                        snapshot,
                        path,
                        ended,
                    },
                    FreshCheck::Order => Mismatch::OrderUnanswered {
                        snapshot,
                        path,
                        ended,
                    },
                }
            }
        }
    }
}

/// Whether `result` is of a kind that starts from what was there last time.
fn is_of_a_warm_kind(result: &StoredResult) -> bool {
    [warm::Warm::ID, warm::WarmSolve::ID].contains(&result.kind())
}
