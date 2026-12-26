//! An instance's display list (docs/prds/geometry-on-the-core.md 5.8,
//! bullet 1): what a drawer draws of the instance, its fixed child
//! `/display`. Contract Example 6: "the parent's displayable geometry is a
//! node whose result is a list: (a, its transform), (b, its transform)",
//! so moving a sub changes its declarer's list, which reads the sub's
//! placement cell, with no kernel work.
//!
//! The list is per instance and not flattened: the instance's own bodies
//! ([`crate::bodies`]) in declaration order, then its own single subs in
//! declaration order, as the old walk drew its own realizations and then
//! recursed into its non-collection subs. A collection sub is in no list
//! (PRD 5.8). A body item holds its name and its aux mark; a sub item its
//! name, its aux mark and its placement: unplaced, the value of its
//! `/at[name]`, or undefined with its class. Each item's mark is its own:
//! a drawer walking the lists from the root hides everything below a
//! hidden sub, as the old engine ORed aux down its walk
//! (`geometry_ops.rs::surface_subtree`).
//!
//! An item is left out only where its read answers absent, a member or sub
//! its guard leaves out, since only places are listed. A body or sub that
//! failed, or whose presence is undetermined, is listed, and the drawer
//! meets that at its own step, so no failure is hidden. A placement cell
//! that failed blocks the list: the sub cannot be placed without it.
//!
//! What the list is made from is handed it as a constant
//! ([`DrawnMembers`]), and `/bodies` names the bodies; the list reads each
//! body's and each sub's node, for presence, and each placed sub's
//! placement cell, in one request.

use std::hash::{Hash, Hasher};

use reify_core::PathName;
use reify_eval_core::{Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Ref};

use crate::bodies::Bodies;
use crate::cause::Class;
use crate::content::content_of;
use crate::core_seam::{self, Answered};
use crate::declarations::INSTANCE;
use crate::drawn_members::{DrawnMembers, DrawnSub};
use crate::kind_ids;
use crate::step_map;

/// The binding of what the list is made from, a constant
/// ([`DrawnMembers`]).
const DRAWN: &str = "drawn";

/// The display list of its declarer, an instance, made from `drawn`.
pub(crate) fn declaration(drawn: &DrawnMembers) -> Declaration {
    Declaration::new(kind_ids::DISPLAY_LIST)
        .bind(INSTANCE, Binding::Declarer(Vec::new()))
        .bind(
            DRAWN,
            Binding::Constant(Input::of(drawn.clone(), drawn.content())),
        )
}

/// An instance's display list: its items, bodies then single subs, each in
/// declaration order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DisplayList(Vec<Drawn>);

impl DisplayList {
    pub(crate) fn items(&self) -> &[Drawn] {
        &self.0
    }

    fn content(&self) -> Hash128 {
        content_of(self)
    }
}

/// One item of a display list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Drawn {
    /// A body of the instance, and whether it is written `aux`.
    Body { name: PathName, hidden: bool },
    /// A single sub of the instance, whether it is written `aux`, and its
    /// placement.
    Sub {
        name: PathName,
        hidden: bool,
        at: Placement,
    },
}

/// Where a sub is placed in its declarer's frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Placement {
    /// Written with no `at`: in its declarer's frame.
    Unplaced,
    /// The value of its placement cell.
    At(reify_ir::Value),
    /// Its placement cell answered undefined, or whether it is there is
    /// undetermined, of this class.
    Undefined(Class),
}

/// A placement, hashed as its variant, then a placement value's content
/// hash, as a cell's result hashes its value.
impl Hash for Placement {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Placement::Unplaced => state.write_u8(0),
            Placement::At(at) => {
                state.write_u8(1);
                at.content_hash().hash(state);
            }
            Placement::Undefined(class) => {
                state.write_u8(2);
                class.hash(state);
            }
        }
    }
}

/// The kind of an instance's `/display`.
pub(crate) struct DisplayListKind;

impl Kind for DisplayListKind {
    type Out = DisplayList;
    const ID: KindId = kind_ids::DISPLAY_LIST;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<DisplayList> {
        let drawn = match core_seam::need::<DrawnMembers, _>(cx, &Ref::binding(DRAWN)).await {
            Ok(drawn) => drawn,
            Err(answered) => return answered,
        };
        let bodies_at = Ref::binding(INSTANCE).step(step_map::bodies());
        let bodies = match core_seam::need::<Bodies, _>(cx, &bodies_at).await {
            Ok(bodies) => bodies,
            Err(answered) => return answered,
        };
        let member = |name: &PathName| Ref::binding(INSTANCE).step(step_map::member(name));
        let placed: Vec<_> = drawn.subs().iter().filter(|sub| sub.is_placed()).collect();
        let placement_at: Vec<Ref> = placed
            .iter()
            .map(|sub| Ref::binding(INSTANCE).step(step_map::at(sub.name())))
            .collect();
        let reads: Vec<Ref> = bodies
            .names()
            .iter()
            .map(member)
            .chain(drawn.subs().iter().map(|sub| member(sub.name())))
            .chain(placement_at.iter().cloned())
            .collect();
        let answered = core_seam::read_cells(cx, &reads).await;
        let (body_reads, rest) = answered.split_at(bodies.names().len());
        let (sub_reads, placement_reads) = rest.split_at(drawn.subs().len());
        let mut items: Vec<Drawn> = bodies
            .names()
            .iter()
            .zip(body_reads)
            .filter(|(_, read)| **read != Answered::Absent)
            .map(|(name, _)| Drawn::Body {
                name: name.clone(),
                hidden: drawn.is_hidden(name),
            })
            .collect();
        let mut placements = placement_reads.iter().zip(&placement_at);
        for (sub, read) in drawn.subs().iter().zip(sub_reads) {
            let placement = sub.is_placed().then(|| {
                placements
                    .next()
                    .expect("one placement read per placed sub, in order")
            });
            match sub_item(sub, read, placement) {
                Ok(item) => items.extend(item),
                Err(answered) => return answered,
            }
        }
        core_seam::value(DisplayList(items))
    }

    fn content(out: &DisplayList) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &DisplayList) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.0.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// The item of the single sub `sub`, from `read`, the read of its node,
/// and `placement`, the read of its placement cell and where that is,
/// where it is placed: none where either answers absent, or the answer
/// that stops the list.
#[allow(
    clippy::result_large_err,
    reason = "the Err is the body's answer, returned at once by value as every helper here returns it"
)]
fn sub_item(
    sub: &DrawnSub,
    read: &Answered,
    placement: Option<(&Answered, &Ref)>,
) -> Result<Option<Drawn>, Produced<DisplayList>> {
    let at = match placement {
        None => Placement::Unplaced,
        Some((Answered::Value(at, _), _)) => Placement::At(at.clone()),
        Some((Answered::Undefined(undefined), _)) => Placement::Undefined(undefined.class()),
        Some((Answered::PresenceUndetermined(class), _)) => Placement::Undefined(*class),
        Some((Answered::Absent, _)) => return Ok(None),
        Some((Answered::Failed | Answered::NotACell, placement_at)) => {
            return Err(core_seam::blocked_by(placement_at.clone()));
        }
    };
    if *read == Answered::Absent {
        return Ok(None);
    }
    Ok(Some(Drawn::Sub {
        name: sub.name().clone(),
        hidden: sub.is_hidden(),
        at,
    }))
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;

    use reify_eval_source::MemberKind;

    use crate::host::{AnswerFailure, DrawnAnswer, Host, HostAnswer, PlacementAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    const PEG: &str =
        "structure def Peg { param w : Length = 10mm  pub let body = box(w, w, w) }\n";

    /// A placed sub `a`, an unplaced sub `b`, an aux sub `c`, a collection
    /// sub `pegs`, a body `own`, an aux body `helper` and a lift `lifted`,
    /// with `a` placed `x` along the x axis.
    fn pair(x: &str) -> String {
        format!(
            "{PEG}structure def Pair {{ sub a : Peg at transform3(orient_identity(), vec3({x}, 0mm, 0mm))  \
             sub b : Peg  aux sub c : Peg  sub pegs : List<Peg>  constraint pegs.count == 2  \
             let own = box(1mm, 1mm, 1mm)  aux let helper = box(2mm, 2mm, 2mm)  \
             let lifted = self.a.body }}\n"
        )
    }

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// The answers at `paths` of `source` loaded at the root `root`, asked
    /// in order on a fresh host.
    fn answers(source: &str, root: &str, paths: &[&str]) -> Vec<HostAnswer> {
        answers_with(&MemberKinds::built(), source, root, paths)
    }

    /// The answers at `paths` of `source` loaded at the root `root` with
    /// `member_kinds`, asked in order on a fresh host.
    fn answers_with(
        member_kinds: &MemberKinds,
        source: &str,
        root: &str,
        paths: &[&str],
    ) -> Vec<HostAnswer> {
        let mut host = Host::new();
        let loaded = host.load(
            &compiled(source),
            member_kinds,
            &[in_entry(root)],
            &Settings::default(),
        );
        paths
            .iter()
            .map(|at| {
                host.answer(&loaded, &path(at))
                    .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
            })
            .collect()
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

    /// The value a placement cell answered.
    fn placement(answer: &HostAnswer) -> PlacementAnswer {
        match answer {
            HostAnswer::Value(value) => PlacementAnswer::At(value.clone()),
            other => panic!("a placement cell answers a value: {other:?}"),
        }
    }

    /// PRD 5.8 bullet 1 and contract Example 6: the instance's bodies in
    /// declaration order, then its single subs in declaration order, each
    /// with its own aux mark, a sub with its placement. A collection sub
    /// (`pegs`) and a lift (`lifted`, no body of `Pair`) are in neither.
    #[test]
    fn the_display_list_lists_each_body_then_each_single_sub_in_declaration_order_with_its_mark_and_placement()
     {
        let [display, at_a] = answers(&pair("50mm"), "Pair", &["Pair/display", "Pair/at[a]"])
            .try_into()
            .expect("two answers");
        assert_eq!(
            display,
            HostAnswer::DisplayList(vec![
                body("own", false),
                body("helper", true),
                sub("a", false, placement(&at_a)),
                sub("b", false, PlacementAnswer::Unplaced),
                sub("c", true, PlacementAnswer::Unplaced),
            ])
        );
    }

    /// An item's mark is its own: the body of the aux sub `c` is listed
    /// unhidden in `c`'s own list, and a drawer hides everything below a
    /// hidden sub.
    #[test]
    fn a_sub_s_display_list_holds_its_own_bodies_and_its_own_marks() {
        assert_eq!(
            answers(&pair("50mm"), "Pair", &["Pair.c/display"]),
            [HostAnswer::DisplayList(vec![body("body", false)])]
        );
    }

    /// Only places are listed: a body or a sub its guard leaves out is not
    /// in the list.
    #[test]
    fn a_body_or_a_sub_its_guard_leaves_out_is_not_listed() {
        let source = format!(
            "{PEG}structure def G {{ param shown : Bool = false  let kept = box(1mm, 1mm, 1mm)  \
             let gone = box(2mm, 2mm, 2mm) where shown  sub s : Peg where shown }}\n"
        );
        assert_eq!(
            answers(&source, "G", &["G/display"]),
            [HostAnswer::DisplayList(vec![body("kept", false)])]
        );
    }

    /// A placement that answers undefined, here read from a root parameter
    /// given no value, lists its sub with an undefined placement, never
    /// leaves it out.
    #[test]
    fn an_undefined_placement_is_listed_undefined() {
        let source = format!(
            "{PEG}structure def U {{ param x : Length  \
             sub u : Peg at transform3(orient_identity(), vec3(x, 0mm, 0mm)) }}\n"
        );
        let [display] = answers(&source, "U", &["U/display"])
            .try_into()
            .expect("one answer");
        match display {
            HostAnswer::DisplayList(items) => match items.as_slice() {
                [
                    DrawnAnswer::Sub {
                        name,
                        hidden: false,
                        at: PlacementAnswer::Undefined(_),
                    },
                ] if name == "u" => {}
                other => panic!("one unhidden sub `u`, placed undefined: {other:?}"),
            },
            other => panic!("a display list: {other:?}"),
        }
    }

    /// A body or a sub whose presence is undetermined, here under the
    /// guard of a root `Bool` given no value, is listed, and the drawer
    /// meets that at its own step: no failure is hidden.
    #[test]
    fn a_body_or_a_sub_of_undetermined_presence_is_listed() {
        let source = format!(
            "{PEG}structure def G {{ param shown : Bool  \
             let b = box(2mm, 2mm, 2mm) where shown  sub s : Peg where shown }}\n"
        );
        let [b, display] = answers(&source, "G", &["G.b", "G/display"])
            .try_into()
            .expect("two answers");
        assert!(
            matches!(
                b,
                HostAnswer::Failed(AnswerFailure::PresenceUndetermined(_))
            ),
            "the guard of `b` is undetermined: {b:?}"
        );
        assert_eq!(
            display,
            HostAnswer::DisplayList(vec![
                body("b", false),
                sub("s", false, PlacementAnswer::Unplaced),
            ])
        );
    }

    /// A body whose read failed is listed: with the cell row emptied the
    /// parameter `w` fails, and so does `b`, which reads it, and the list
    /// still holds `b`.
    #[test]
    fn a_body_whose_read_failed_is_listed() {
        let source = "structure def F { param w : Length = 2mm  let b = box(w, w, w) }\n";
        let emptied = MemberKinds::built().without_row(MemberKind::Cell);
        let [b, display] = answers_with(&emptied, source, "F", &["F.b", "F/display"])
            .try_into()
            .expect("two answers");
        assert_eq!(
            b,
            HostAnswer::Failed(AnswerFailure::Blocked),
            "`b` reads `w`, a cell with no kind"
        );
        assert_eq!(display, HostAnswer::DisplayList(vec![body("b", false)]));
    }

    /// A placement cell that failed blocks the list: the sub cannot be
    /// placed without it. With the cell row emptied the parameter `x`
    /// fails, and so does the placement of `e`, which reads it, while `e`,
    /// an instance with no member, is there.
    #[test]
    fn a_failed_placement_blocks_the_list() {
        let source = "structure def E { }\n\
                      structure def P { param x : Length = 5mm  \
                      sub e : E at transform3(orient_identity(), vec3(x, 0mm, 0mm)) }\n";
        let emptied = MemberKinds::built().without_row(MemberKind::Cell);
        let [at_e, own, display] = answers_with(
            &emptied,
            source,
            "P",
            &["P/at[e]", "P.e/display", "P/display"],
        )
        .try_into()
        .expect("three answers");
        assert_eq!(
            at_e,
            HostAnswer::Failed(AnswerFailure::Blocked),
            "the placement of `e` reads `x`, a cell with no kind"
        );
        assert_eq!(own, HostAnswer::DisplayList(Vec::new()), "`e` is there");
        assert_eq!(display, HostAnswer::Failed(AnswerFailure::Blocked));
    }

    /// Contract Example 6: moving a sub changes its declarer's list, which
    /// holds its placement, and not the sub's own list.
    #[test]
    fn moving_a_sub_changes_its_declarer_s_display_list_and_not_the_sub_s() {
        let at = ["Pair/display", "Pair.a/display"];
        let fifty = answers(&pair("50mm"), "Pair", &at);
        let sixty = answers(&pair("60mm"), "Pair", &at);
        assert_ne!(
            fifty[0], sixty[0],
            "the declarer's list holds a's placement"
        );
        assert_eq!(fifty[1], sixty[1], "a's own list holds no placement of a");
    }
}
