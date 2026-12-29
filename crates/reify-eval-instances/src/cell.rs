//! The cell kind (PRD 5.4 and 5.5): a parameter or a `let`, evaluated from
//! its unit of source in rounds. Each need of the rounds is answered by one
//! batched read of the cells it names; the body answers the value, with
//! why it is undefined where it is, blocked by the first failed read, or
//! this crate's failure naming what the unit asks that no kind evaluates
//! yet. A cell with no unit, a parameter with no default, has no value
//! given, and answers undefined.
//!
//! Such a cell reads the root marker, its dependency on whether its
//! instance is a root (PRD 5.4): no value given is partial at a root and
//! other below one. A sub's instance binds no marker, which is why the
//! two-places run leaves such a root out.
//!
//! A guarded cell, a guard cell under an enclosing guard included, chooses
//! its declaration by its guards before anything else, by rule E
//! ([`declaration_choice::choose`]). A cell whose name has several
//! declarations binds each one's own default at that declaration's
//! position ([`crate::declarations::at_position`]), and reads only the
//! chosen one's: its unit, or, under a false braces guard, its default.
//! An argument given the name is bound once, shared by every declaration,
//! and wins over each own default as it does over one. A parameter given a
//! braces argument under a guard binds no unit: which unit it evaluates is
//! the guard's to say. It binds the guard's `k`, and reads that guard's
//! cell: true, it evaluates the argument; false, its own default, which for
//! a parameter whose default is `auto` is the decision its instance's solve
//! made for it, read as an unknown's cell reads one
//! ([`crate::decision::Decision::cell_result`]), or it has no value given;
//! undefined, it is undefined of the guard's class;
//! failed, it is blocked by the guard. A cell with a unit reads no guard
//! `k`, so only a cell with none pays that read. An argument handed down by
//! path under a guard ([`crate::handed_arguments`]) is guarded by a cell of
//! the instance its braces are written on: the cell reads that guard, and
//! evaluates the argument, through the line's bindings
//! ([`Roots::HANDED_ARGUMENT`]), and its own default at its own instance.
//!
//! A parameter given an `auto` argument binds no unit either: the argument
//! is an unknown of its writer, a cell at `/auto[site]` below the writer
//! ([`crate::argument_unknowns`]), which it reads and passes on: its value;
//! undefined, as a read of it, of its class; nothing there, undefined of
//! class other; presence undetermined, undefined of that class; failed,
//! blocked by it. Under a braces guard, that unknown is the argument the
//! guard chooses where it holds.
//!
//! A parameter of an instance made by an expression binds no unit either:
//! it answers the argument it was made with, which holds why it is
//! undefined where it is ([`crate::made_arguments`]).
//!
//! A cell whose own unit writes `auto`s as constructor calls' arguments
//! that rule F anchors, its own default under a false braces guard
//! included, reads each at its site below the instance its names are read
//! through, the owner that declares that unknown's cell
//! ([`crate::auto_sites`]).
//!
//! A cell whose value is exactly one its unit's last round made answers,
//! beside it, the class of the arguments that value was made with that had
//! no value (D10(h), [`crate::cell_result`]).
//!
//! A cell whose value is a structure value declares, from that value, the
//! instance opened from it, at `/open` below itself, however it came by the
//! value ([`open::declaration`]): a child of its result, run only where
//! something reads through it.
//!
//! The geometry member kind runs this same body ([`body`]), naming itself
//! where the body answers a failure of its own
//! ([`crate::geometry_member`]).

use reify_core::AutoSite;
use reify_eval_core::{Cx, Declaration, Hash128, Kind, KindId, Produced, Ref, Step};
use reify_eval_source::Unit;
use reify_ir::Value;

use crate::adapter::drive::{self, Ended};
use crate::adapter::open;
use crate::adapter::roots::Roots;
use crate::auto_sites::AutosAt;
use crate::cause::{Class, Undefined};
use crate::cell_result::CellResult;
use crate::core_seam::{self, Answered};
use crate::decision::Decision;
use crate::declaration_choice;
use crate::declarations::{
    ARGUMENT_GUARD, ARGUMENT_HANDED, ARGUMENT_INSTANCE, ARGUMENT_WRITER, AT_ROOT, AUTOS_AT, AtRoot,
    DECISION, DEFAULT, GUARDED_ARGUMENT, INSTANCE, MADE_ARGUMENT, Position, UNIT, WRITER,
    WRITERS_UNKNOWN, at_position,
};
use crate::guards::{self, GuardReading};
use crate::kind_ids;
use crate::made_arguments::MadeArgument;
use crate::step_map;

pub(crate) struct CellKind;

impl Kind for CellKind {
    type Out = CellResult;
    const ID: KindId = kind_ids::CELL;
    const VERSION: u32 = 20;

    async fn run(cx: &Cx) -> Produced<CellResult> {
        body(cx, Self::ID).await
    }

    fn content(out: &CellResult) -> Option<Hash128> {
        Some(out.content())
    }

    /// `/open`, the instance opened from the structure value `out` holds,
    /// each field it holds undefined of the class its value was made with,
    /// else other.
    fn declares(out: &CellResult, step: &Step) -> Option<Declaration> {
        if *step != step_map::open() {
            return None;
        }
        open::declaration(&out.value, out.made_with.unwrap_or(Class::Other))
    }

    fn steps(out: &CellResult) -> impl Iterator<Item = Step> {
        open::opens(&out.value).then(step_map::open).into_iter()
    }

    fn size(out: &CellResult) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.diagnostics.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// A cell's body, run by the kind `kind`: its declaration chosen by its
/// guards, then its value from its unit, its arguments or its defaults, as
/// this module says. `kind` is named by the failures the body answers of
/// its own.
pub(crate) async fn body(cx: &Cx, kind: KindId) -> Produced<CellResult> {
    let position = match declaration_choice::choose(cx, kind).await {
        Ok(position) => position,
        Err(answered) => return answered,
    };
    match core_seam::optional::<Unit, _>(cx, &Ref::binding(UNIT)).await {
        Ok(Some(unit)) => own_unit_evaluated(cx, kind, &unit, Position::Only).await,
        Ok(None) => without_a_shared_unit(cx, kind, position).await,
        Err(answered) => answered,
    }
}

/// The cell with no unit every declaration of its name shares: the own
/// unit of the declaration at `position`, where it has several; else the
/// argument it was made with; else without a unit.
async fn without_a_shared_unit(cx: &Cx, kind: KindId, position: Position) -> Produced<CellResult> {
    if let Position::Of(_) = position {
        let own = Ref::binding(at_position(UNIT, position));
        match core_seam::optional::<Unit, _>(cx, &own).await {
            Ok(Some(unit)) => return own_unit_evaluated(cx, kind, &unit, position).await,
            Ok(None) => {}
            Err(answered) => return answered,
        }
    }
    match core_seam::optional::<MadeArgument, _>(cx, &Ref::binding(MADE_ARGUMENT)).await {
        Ok(Some(argument)) => core_seam::value(argument.result()),
        Ok(None) => without_a_unit(cx, kind, position).await,
        Err(answered) => answered,
    }
}

/// The cell with no unit and no made argument: under its argument's guard,
/// falling back to the own default of the declaration at `position`; given
/// its writer's unknown; or with no value given.
async fn without_a_unit(cx: &Cx, kind: KindId, position: Position) -> Produced<CellResult> {
    match core_seam::optional::<u64, _>(cx, &Ref::binding(ARGUMENT_GUARD)).await {
        Ok(Some(k)) => under_argument_guard(cx, kind, *k, position).await,
        Ok(None) => match writers_unknown_site(cx).await {
            Ok(Some(site)) => writers_unknown(cx, WRITER, &site).await,
            Ok(None) => no_value_given(cx).await,
            Err(answered) => answered,
        },
        Err(answered) => answered,
    }
}

/// The site of the writer's unknown the cell is given, where it is given
/// one.
async fn writers_unknown_site(cx: &Cx) -> Result<Option<AutoSite>, Produced<CellResult>> {
    let site = core_seam::optional::<AutoSite, _>(cx, &Ref::binding(WRITERS_UNKNOWN)).await?;
    Ok(site.map(|site| (*site).clone()))
}

/// The cell given the unknown at `site` of the writer bound as `writer`:
/// what that unknown answers, passed on. For a claim handed down by path
/// the writer is the instance's binding for the line, [`WRITER`] for an
/// unguarded one, [`ARGUMENT_WRITER`] under a guard.
///
/// # Panics
///
/// If that unknown is no cell, which the writer never declares it.
async fn writers_unknown(cx: &Cx, writer: &str, site: &AutoSite) -> Produced<CellResult> {
    let at = Ref::binding(writer).step(step_map::auto(site));
    let read = core_seam::read_cells(cx, std::slice::from_ref(&at))
        .await
        .pop()
        .expect("one read gives one answer");
    let undefined = |class: Class| {
        core_seam::value(CellResult::new(
            Value::Undef,
            Undefined::read(vec![(at.clone(), class)]),
            &[],
        ))
    };
    match read {
        Answered::Value(value, _) => core_seam::value(CellResult::new(value, None, &[])),
        Answered::Undefined(why) => undefined(why.class()),
        Answered::Absent => undefined(Class::Other),
        Answered::PresenceUndetermined(class) => undefined(class),
        Answered::Failed => core_seam::blocked_by(at),
        Answered::NotACell => {
            panic!("the writer's unknown at {at:?} is declared a cell, but it is none")
        }
    }
}

/// The cell given an argument under the braces guard `k` of its instance,
/// or, for an argument handed down by path, of the instance its line's
/// braces are written on: the argument where the guard holds, its writer's
/// unknown or a unit, the handed one read through that instance and its
/// writer ([`Roots::HANDED_ARGUMENT`]); else the own default of the
/// declaration at `position`, read at its own instance.
///
/// # Panics
///
/// As [`guards::reading`] says.
async fn under_argument_guard(
    cx: &Cx,
    kind: KindId,
    k: u64,
    position: Position,
) -> Produced<CellResult> {
    let handed = match core_seam::optional::<(), _>(cx, &Ref::binding(ARGUMENT_HANDED)).await {
        Ok(flag) => flag.is_some(),
        Err(answered) => return answered,
    };
    let (guard_at, writer, roots) = if handed {
        (ARGUMENT_INSTANCE, ARGUMENT_WRITER, Roots::HANDED_ARGUMENT)
    } else {
        (INSTANCE, WRITER, Roots::OWN)
    };
    let at = Ref::binding(guard_at).step(step_map::braces_guard(k));
    match guards::reading(&at, k, guards::read(cx, &at).await) {
        GuardReading::Holds => match writers_unknown_site(cx).await {
            Ok(Some(site)) => writers_unknown(cx, writer, &site).await,
            Ok(None) => from_unit(cx, kind, GUARDED_ARGUMENT, roots).await,
            Err(answered) => answered,
        },
        GuardReading::DoesNotHold => own_default(cx, kind, position).await,
        GuardReading::Failed => core_seam::blocked_by(at),
        GuardReading::Undetermined(class) => core_seam::value(CellResult::new(
            Value::Undef,
            Undefined::read(vec![(at, class)]),
            &[],
        )),
    }
}

/// The cell given an argument under a guard that is false: the default
/// unit of the declaration at `position`; else the decision its solve made
/// for it, where it is bound one; else with no value given.
async fn own_default(cx: &Cx, kind: KindId, position: Position) -> Produced<CellResult> {
    let own = |name: &str| Ref::binding(at_position(name, position));
    match core_seam::optional::<Unit, _>(cx, &own(DEFAULT)).await {
        Ok(Some(unit)) => own_unit_evaluated(cx, kind, &unit, position).await,
        Ok(None) => match core_seam::optional::<Decision, _>(cx, &own(DECISION)).await {
            Ok(Some(decision)) => core_seam::value(decision.cell_result()),
            Ok(None) => no_value_given(cx).await,
            Err(answered) => answered,
        },
        Err(answered) => answered,
    }
}

/// The cell evaluated from the unit its binding `unit` names, its
/// references read through `roots`, or, with none bound, with no value
/// given.
async fn from_unit(cx: &Cx, kind: KindId, unit: &str, roots: Roots) -> Produced<CellResult> {
    match core_seam::optional::<Unit, _>(cx, &Ref::binding(unit)).await {
        Ok(Some(unit)) => evaluated(cx, kind, &unit, None, roots).await,
        Ok(None) => no_value_given(cx).await,
        Err(answered) => answered,
    }
}

/// The cell with no value given, partial where its instance is a root.
async fn no_value_given(cx: &Cx) -> Produced<CellResult> {
    match core_seam::optional::<AtRoot, _>(cx, &Ref::binding(AT_ROOT)).await {
        Ok(at_root) => core_seam::value(CellResult::no_value_given(at_root.is_some())),
        Err(answered) => answered,
    }
}

/// The cell evaluated from `unit`, of the declaration at `position` of its
/// name, or shared by every declaration at [`Position::Only`], the
/// constructor `auto`s it writes named where its binding `AUTOS_AT` at that
/// position says, where it is bound one.
async fn own_unit_evaluated(
    cx: &Cx,
    kind: KindId,
    unit: &Unit,
    position: Position,
) -> Produced<CellResult> {
    let autos_at = Ref::binding(at_position(AUTOS_AT, position));
    match core_seam::optional::<AutosAt, _>(cx, &autos_at).await {
        Ok(autos_at) => evaluated(cx, kind, unit, autos_at.as_deref(), Roots::OWN).await,
        Err(answered) => answered,
    }
}

/// The cell evaluated from `unit`, the constructor `auto`s it writes named
/// at `autos_at`, where it writes any, its references read through
/// `roots`; what it does not build answered as a failure of `kind`.
async fn evaluated(
    cx: &Cx,
    kind: KindId,
    unit: &Unit,
    autos_at: Option<&AutosAt>,
    roots: Roots,
) -> Produced<CellResult> {
    match drive::run_rooted(cx, unit, autos_at, roots).await {
        Ended::Finished(end) => core_seam::value(
            CellResult::new(end.value, end.undefined, &end.diagnostics).made_with(end.made_with),
        ),
        Ended::Blocked(at) => core_seam::blocked_by(at),
        Ended::Unsupplied(failure) => core_seam::failed(kind, &failure),
    }
}
