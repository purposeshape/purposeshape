//! What a node's end does to the index, the wait relation and the
//! requests: a final answer, or a failure outside the inputs. The executor
//! acts on what each returns.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::content::Content;
use crate::dependence::Dependence;
use crate::engine::{EngineUse, Engines};
use crate::entry::{Entry, Views};
use crate::erased_kind::ErasedKind;
use crate::event::{ClaimFailure, RequestId};
use crate::failure::{Failure, Panicked};
use crate::hash::Hash128;
use crate::index::{Indexes, LastResult, NodeKey};
use crate::kinds::Kinds;
use crate::limits::Limits;
use crate::nonce::{Nonces, Unique};
use crate::outcome::{Erased, Outcome};
use crate::path_table::{PathId, PathTable};
use crate::previous::{self, KeptState};
use crate::produced::Claim;
use crate::requests::Requests;
use crate::store::{Answering, Filing, Store, StoredResult};
use crate::task::Finished;
use crate::unrepeatable::Origin;
use crate::waits::{Loosened, Waits};

/// Where a finished body's node is: its path, among the core's paths, in
/// a state with these limit settings, outside every view or not.
pub(crate) struct Place<'a> {
    pub path: PathId,
    pub paths: &'a PathTable,
    pub limits: &'a Limits,
    pub outside_views: bool,
    /// The engine each resource of the core states, which a record of
    /// what the run's trials rested on is framed against.
    pub engines: &'a Engines,
}

/// A finished run's `outcome`, with what it is to the store as its kind's
/// functions beside its body give it: `leaf`, the content the kind hashes
/// a value by (`Content::leaf_of`), and `value_bytes`, what the value
/// costs. A failure or absent has neither.
pub(crate) struct Measured {
    pub outcome: Outcome<Erased>,
    pub leaf: Option<Hash128>,
    pub value_bytes: u64,
}

/// `outcome`, which a run of `kind` just produced, measured: its kind's
/// `content`, then its `size`, each called once and neither for a failure
/// or absent. The panic, where either panicked: the run then ends as a
/// body that panics does, and nothing is filed for it (contract 9; Leo's
/// ruling of 2026-12-20, esc-12076-3).
pub(crate) fn measured(
    outcome: Outcome<Erased>,
    kind: &dyn ErasedKind,
) -> Result<Measured, Panicked> {
    let leaf = Content::leaf_of(&outcome, kind)?;
    let value_bytes = match &outcome {
        Outcome::Value(value) => kind.size(&**value)?,
        Outcome::Failure(_) | Outcome::Absent => 0,
    };
    Ok(Measured {
        outcome,
        leaf,
        value_bytes,
    })
}

/// Files the outcome of `measured`, which the body `finished` left produced
/// at `place`, with `claim`, the claim its run stands by (`stood_by`),
/// in `store` at the end of the chain its reads took it
/// through, and returns
/// the node's final answer with its content, the children its run
/// declared with their declarations, the level of the deepest substitution it depended
/// on, what it read, the engines of the sections it asked for and, where the record of what its trials rested on was
/// made, its members and what its views read outside them. The record is framed against the engines `place` gives. The content of a value not hashed by value is that of the chain's
/// key, which covers what the run read through its views, and, where the
/// result was not claimed deterministic, of a nonce `nonces` mints for it;
/// but a result that is the value last time's answer gave the run,
/// returned again, keeps that answer's content, and the state it was
/// handed where it kept none (`content_and_state`). A run that read
/// through a view is filed after the record of what its trials rested on,
/// at the key of its first such read, and not at all where that cannot be
/// recorded; a run that opened a view and never read through one is not
/// filed. The answer is the result the store keeps where the run is
/// filed, which is the first filed at its key: at most one result per key
/// is live (contract 5.6), and a later run's own result is dropped, with
/// what it holds. The answer remembers the key the store reports it holds
/// that result at (`Entry::stored_at`), none where the run is filed
/// nowhere or the store returned its result unfiled (`Answering`). The
/// result's claim, recorded beside it and on the answer, is the body's,
/// but a view-opener whose trials took a result not
/// claimed deterministic, or one whose run asked for last time, is not
/// deterministic, whatever its body claims (contract 5.6, as ruled,
/// esc-10573-3). Whether the run asked for last time is recorded beside
/// the result and on the answer too. Where the result is claimed deterministic and the
/// dropped result differs from the one kept, the claim is shown false
/// (`held_differs`). Where comparing the two meets a panic in the kind's
/// `content` on the kept result, the answer is instead the failure that
/// names the panic (`Failure::FunctionPanicked`), given in the snapshot's
/// index only and answered from no key, while the store keeps the held
/// result; no claim is shown false (contract 9; Leo's ruling of
/// 2026-12-20, esc-12076-3). A result
/// that depended on a substitution is filed like any other (contract 6):
/// the supposed contents it read are in its key, so a lookup finds it
/// wherever what it reads has those contents.
pub(crate) fn filed(
    finished: Finished,
    measured: Measured,
    claim: Claim,
    nonces: &mut Nonces,
    kinds: &Kinds,
    store: &mut Store,
    place: Place<'_>,
) -> Filed {
    let Finished {
        declaration,
        chain,
        children,
        dependence,
        opened_view,
        recording,
        reads,
        run_declarers,
        kept: kept_state,
        used_previous: _,
        asked_last_time,
        last,
    } = finished;
    let kind = kinds
        .get(declaration.kind())
        .expect("a body runs only for a kind the core was built with");
    let claim = if recording.trials_took_nondeterministic() {
        Claim::NotDeterministic
    } else {
        claim
    };
    let key = chain.key().hash();
    let engines: Arc<[EngineUse]> = chain.engines().into();
    let Measured {
        outcome,
        leaf,
        value_bytes,
    } = measured;
    let (content, kept_state, nonce) = content_and_state(
        &outcome,
        kept_state,
        last.as_ref(),
        leaf,
        key,
        claim,
        nonces,
    );
    let keyed = matches!(&outcome, Outcome::Value(_)) && leaf.is_none();
    let filing = Filing {
        outside_views: place.outside_views,
        origin: Origin {
            nonce: nonce && keyed,
            keyed,
        },
    };
    let result = StoredResult {
        kind: declaration.kind(),
        outcome,
        content,
        claim,
        kept: kept_state,
        value_bytes,
        asked_last_time,
    };
    let (views, answering) = if !opened_view {
        (Views::NoneOpened, store.file(chain, result, filing))
    } else if chain.has_read_through_view() {
        let declared = declaration.content();
        let recorded = recording.finish(
            place.path,
            declared,
            place.limits,
            place.paths,
            kinds,
            place.engines,
        );
        match recorded {
            Some((rested_on, trials)) => {
                let answering = store.file_rested_on(chain, rested_on, result, filing);
                (Views::Opened(Some(trials)), answering)
            }
            None => (Views::Opened(None), Answering::Unfiled(result)),
        }
    } else {
        (Views::Opened(None), Answering::Unfiled(result))
    };
    let held = match &answering {
        Answering::At(_, kept) if claim == Claim::Deterministic => {
            held_differs(kept, content, kind, key)
        }
        Answering::At(..) | Answering::Unfiled(_) => Ok(false),
    };
    let claim_failure = matches!(held, Ok(true)).then_some(ClaimFailure::OtherContentThanHeld);
    let (answer, stored_at) = answering.into_parts();
    let entry = Entry {
        declaration: Some(declaration),
        children_declared: children,
        reads: reads.into(),
        views,
        run_declarers,
        claim: Some(answer.claim),
        kept: answer.kept,
        asked_last_time: answer.asked_last_time,
        stored_at,
        engines,
        ..Entry::settled(answer.outcome, answer.content, dependence)
    };
    let entry = match held {
        Ok(_) => entry,
        Err(panicked) => {
            let failure = Failure::from(panicked);
            Entry {
                content: Content::of_failure(&failure),
                outcome: Outcome::Failure(failure),
                stored_at: None,
                ..entry
            }
        }
    };
    Filed {
        entry,
        claim_failure,
    }
}

/// The content of `outcome`, which a run produced at the key hashed as
/// `key` with `claim`, its kind hashing it by `leaf`
/// (`Content::leaf_of`), and the state kept beside it, given
/// `kept`, the state the run kept, and `last`, last time's answer at its
/// path where the run was given it (contract 5.6, 5.7, as ruled,
/// esc-10572-4). A result that is that answer's value returned again keeps
/// its content, and no nonce is minted for it; beside it stays the run's
/// own state where it kept one, else the state it was handed. Any other has
/// its content as `Content::of_produced` makes it, with a nonce `nonces`
/// mints where the claim calls for one, and the run's own state. Last,
/// whether a nonce was minted for it.
fn content_and_state(
    outcome: &Outcome<Erased>,
    kept: Option<KeptState>,
    last: Option<&LastResult>,
    leaf: Option<Hash128>,
    key: Hash128,
    claim: Claim,
    nonces: &mut Nonces,
) -> (Content, Option<KeptState>, bool) {
    match last {
        Some(last) if previous::returned_again(outcome, &last.given.outcome) => (
            last.content,
            kept.or_else(|| last.given.state.clone()),
            false,
        ),
        _ => {
            let unique = nonces.unique(claim);
            let minted = matches!(unique, Unique::ToRun(_));
            (
                Content::of_produced(outcome, leaf, key, unique),
                kept,
                minted,
            )
        }
    }
}

/// The claim a finished run stands by (contract 5.6, 5.7): its body's
/// `claim`, except that a body that used `previous` returns a result that
/// is not deterministic, whatever it claims. One that was given nothing
/// ran cold, and keeps its body's claim even where it asked for last time;
/// a view-opener whose trials took its result does not (`filed`;
/// contract 5.6).
pub(crate) fn stood_by(claim: Claim, used_previous: bool) -> Claim {
    if used_previous {
        Claim::NotDeterministic
    } else {
        claim
    }
}

/// A finished run's final answer, and how its claim of determinism proved
/// false where it did at its filing.
pub(crate) struct Filed {
    pub entry: Entry,
    pub claim_failure: Option<ClaimFailure>,
}

/// Whether `kept`, the result held at the key hashed as `key`, differs
/// from the result of content `own` a run of `kind` claimed deterministic
/// there, by the content each has as a claim of determinism. The run's own
/// content is that already; a kept result of the same content is the same.
/// The panic, where the kind's `content` panics on the kept result: that
/// is a panic beside the body on a result already stored, so `filed`
/// gives the node the failure that names it in place of the held result,
/// in the snapshot's index only, and shows no claim false (contract 9;
/// Leo's ruling of 2026-12-20, esc-12076-3).
fn held_differs(
    kept: &StoredResult,
    own: Content,
    kind: &dyn ErasedKind,
    key: Hash128,
) -> Result<bool, Panicked> {
    if kept.content == own {
        return Ok(false);
    }
    let leaf = Content::leaf_of(&kept.outcome, kind)?;
    Ok(Content::of_deterministic(&kept.outcome, leaf, key) != own)
}

/// Who a final answer concerns: the live requests to tell, the paths that
/// waited on it as their parent and can now be worked out, the nodes that
/// deferred to it, which answer as it does, and the bodies whose reads it
/// was the last to answer; how many other index entries filing it touched
/// and how many bookkeeping steps it took (`Indexes::file`); and what its
/// waits and its wanting ending loosened in the wait relation.
#[must_use = "what it loosened is work no demanded path may wait on, owed to `loose`"]
pub(crate) struct Answered {
    pub tell: BTreeSet<RequestId>,
    pub resolve: Vec<NodeKey>,
    pub follow: Vec<NodeKey>,
    pub resume: Vec<NodeKey>,
    pub touched: u64,
    pub bookkeeping: u64,
    pub loosened: Loosened,
}

/// The nodes waiting on another's answer rather than on reads of their
/// own: the paths waiting on their parent, and the nodes deferring to the
/// same path in the state their view was opened in, each with the level
/// of the deepest substitution it had depended on when it deferred; and
/// the core's paths, which name what they wait on.
pub(crate) struct Waiting<'a> {
    pub resolving: &'a mut BTreeSet<NodeKey>,
    pub deferring: &'a mut BTreeMap<NodeKey, Dependence>,
    pub paths: &'a PathTable,
}

/// Files `entry` as the final answer at `key`, and releases what waited on
/// it, as `released` does, with how many other index entries filing it
/// touched.
pub(crate) fn answered(
    key: NodeKey,
    entry: Entry,
    indexes: &mut Indexes,
    waits: &mut Waits,
    requests: &mut Requests,
    waiting: Waiting<'_>,
) -> Answered {
    let filed = indexes.file(key.state, key.path, entry, waiting.paths);
    Answered {
        touched: filed.touched,
        bookkeeping: filed.bookkeeping,
        ..released(key, waits, requests, waiting)
    }
}

/// Who the final answer now counting as answered at `key` concerns: the
/// live requests that wanted it and those owed it, told it pending there
/// and still demanding it (contract 9, as ruled, esc-10574-4), are told it;
/// no request wants it or is owed it, and nothing awaits it, from then on;
/// each node of `waiting` that waited on it stops waiting. It files
/// nothing, so it touches no other entry.
pub(crate) fn released(
    key: NodeKey,
    waits: &mut Waits,
    requests: &mut Requests,
    waiting: Waiting<'_>,
) -> Answered {
    let (mut resolve, mut follow, mut resume) = (Vec::new(), Vec::new(), Vec::new());
    let (freed, loosened) = waits.release(key);
    for waiter in freed {
        if waiting.resolving.remove(&waiter) {
            resolve.push(waiter);
        } else if waiting.deferring.remove(&waiter).is_some() {
            if !crate::scratch("f3") {
                follow.push(waiter);
            }
        } else {
            resume.push(waiter);
        }
    }
    let (mut tell, unwanted) = requests.settle(&key, waits);
    tell.extend(requests.owed_final(&key));
    Answered {
        tell,
        resolve,
        follow,
        resume,
        touched: 0,
        bookkeeping: 0,
        loosened: loosened.and(unwanted),
    }
}

/// Who a failure outside the inputs at a node concerns: the live requests
/// to tell it is pending, and the nodes that waited on it, which are to be
/// dropped and fail the same way; and what its waits, its waiters' waits
/// and its wanting ending loosened in the wait relation.
#[must_use = "what it loosened is work no demanded path may wait on, owed to `loose`"]
pub(crate) struct FailedOutside {
    pub tell: BTreeSet<RequestId>,
    pub dropped: Vec<NodeKey>,
    pub loosened: Loosened,
}

/// Ends the node at `key` with a failure outside the inputs (contract 9):
/// nothing is indexed, no request wants it from then on, and it and each
/// node waiting on it stop waiting on anything (point 13). Each request
/// that wanted it is to be told it pending, but for one already owed its
/// final answer, which is never told pending there again; each told that
/// still demands it is owed its final answer from then on, though the core
/// works for none of them on that account (contract 9, as ruled,
/// esc-10574-4). The waits of the nodes waiting on it end as one cut.
pub(crate) fn failed_outside(
    key: NodeKey,
    waits: &mut Waits,
    requests: &mut Requests,
) -> FailedOutside {
    let loosened = waits.forget(key);
    let dropped = waits.waiters(key);
    let loosened = loosened.and(waits.forget_all(dropped.iter().copied()));
    let (mut tell, unwanted) = requests.settle(&key, waits);
    tell.retain(|request| !requests.is_owed_final(*request, key));
    for request in &tell {
        requests.note_told_pending(*request, key);
    }
    FailedOutside {
        tell,
        dropped,
        loosened: loosened.and(unwanted),
    }
}
