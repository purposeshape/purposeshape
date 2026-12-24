//! An instance's export set (docs/prds/geometry-on-the-core.md 5.8,
//! bullet 2): the bodies an export of the instance writes, placed in its
//! frame, its fixed child `/export-set`. Leaf λ (#12304) and the session's
//! root export read it.
//!
//! The old engine's rule, carried exactly: an instance exports its final
//! body, the last in declaration order among all its bodies, aux ones
//! included, then dropped if it is aux
//! (`geometry_ops.rs::non_final_realization_indices`, esc-3905-277). The
//! old engine took the highest realization that made a shape; on this core
//! that is the last body whose read is not absent, so a last body its
//! guard leaves out is not the final one. A read that failed blocks the
//! set whatever the body's mark. A final body written `aux` whose presence
//! is undetermined leaves the instance's own entry undetermined only
//! where, were it absent, an earlier body would add one: there it answers
//! undefined, of its class, and otherwise nothing.
//!
//! Then each single sub not written `aux` adds its own set, each entry
//! placed by the sub's `at`, in declaration order, as
//! `surface_export_bodies` leaves out what is aux or below an aux sub. A
//! collection sub adds nothing (PRD 5.8).
//!
//! An entry is a shape description, or undefined with its class: an
//! undefined final body, a sub's set or placement undefined, or a presence
//! undetermined. Undefined is no failure, and it is never left out, so an
//! export answers undefined rather than write a file missing a solid. A
//! read that failed blocks the set. A final body whose value is defined
//! and no shape is a defect of the bodies rule, answered
//! [`Unbuilt::BodyIsNoShape`] whatever its mark.
//!
//! What the set is made from is handed it as a constant
//! ([`DrawnMembers`]), and `/bodies` names the bodies. The set reads each
//! body's node and each placed sub's placement cell as cells in one
//! request, then each sub's own set in a second.

use std::hash::{Hash, Hasher};

use reify_core::PathName;
use reify_eval_core::{Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Ref};
use reify_ir::{GeometryDescription, Value};

use crate::bodies::Bodies;
use crate::cause::Class;
use crate::content::content_of;
use crate::core_seam::{self, Answered, Read};
use crate::declarations::INSTANCE;
use crate::drawn_members::DrawnMembers;
use crate::failure::{InstanceFailure, Unbuilt};
use crate::kind_ids;
use crate::placing;
use crate::step_map;

/// The binding of what the set is made from, a constant
/// ([`DrawnMembers`]).
const DRAWN: &str = "drawn";

/// The export set of its declarer, an instance, made from `drawn`.
pub(crate) fn declaration(drawn: &DrawnMembers) -> Declaration {
    Declaration::new(kind_ids::EXPORT_SET)
        .bind(INSTANCE, Binding::Declarer(Vec::new()))
        .bind(
            DRAWN,
            Binding::Constant(Input::of(drawn.clone(), drawn.content())),
        )
}

/// An instance's export set: its own final body, then each of its subs'
/// sets, placed in its frame.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ExportSet(Vec<Exported>);

impl ExportSet {
    pub(crate) fn entries(&self) -> &[Exported] {
        &self.0
    }

    fn content(&self) -> Hash128 {
        content_of(self)
    }
}

/// One entry of an export set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Exported {
    /// A shape to export, in the instance's frame.
    Shape(GeometryDescription),
    /// A body to export whose shape is undefined, or whose presence is
    /// undetermined, of this class.
    Undefined(Class),
}

/// An entry, hashed as its variant, then a shape's content hash.
impl Hash for Exported {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Exported::Shape(shape) => {
                state.write_u8(0);
                shape.content().hash(state);
            }
            Exported::Undefined(class) => {
                state.write_u8(1);
                class.hash(state);
            }
        }
    }
}

/// The kind of an instance's `/export-set`.
pub(crate) struct ExportSetKind;

impl Kind for ExportSetKind {
    type Out = ExportSet;
    const ID: KindId = kind_ids::EXPORT_SET;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<ExportSet> {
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
        let shown: Vec<_> = drawn.subs().iter().filter(|sub| !sub.is_hidden()).collect();
        let body_at: Vec<Ref> = bodies.names().iter().map(member).collect();
        let placement_at: Vec<Ref> = shown
            .iter()
            .filter(|sub| sub.is_placed())
            .map(|sub| Ref::binding(INSTANCE).step(step_map::at(sub.name())))
            .collect();
        let reads: Vec<Ref> = body_at.iter().chain(&placement_at).cloned().collect();
        let answered = core_seam::read_cells(cx, &reads).await;
        let (body_reads, placement_reads) = answered.split_at(body_at.len());
        let set_at: Vec<Ref> = shown
            .iter()
            .map(|sub| member(sub.name()).step(step_map::export_set()))
            .collect();
        let sets = core_seam::read_each::<ExportSet>(cx, &set_at).await;

        let mut entries = Vec::new();
        match own_entry(&drawn, bodies.names(), body_reads, &body_at) {
            Ok(entry) => entries.extend(entry),
            Err(answered) => return answered,
        }

        let mut placements = placement_reads.iter().zip(&placement_at);
        for ((sub, set), set_at) in shown.iter().zip(&sets).zip(&set_at) {
            let placement = sub.is_placed().then(|| {
                placements
                    .next()
                    .expect("one placement read per placed sub shown, in order")
            });
            match sub_entries(set, set_at, placement) {
                Ok(added) => entries.extend(added),
                Err(answered) => return answered,
            }
        }
        core_seam::value(ExportSet(entries))
    }

    fn content(out: &ExportSet) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &ExportSet) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.0.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// The instance's own entry, its final body's, from `reads` of its bodies
/// `names` at `at`, or the answer that stops the set.
#[allow(
    clippy::result_large_err,
    reason = "the Err is the body's answer, returned at once by value as every helper here returns it"
)]
fn own_entry(
    drawn: &DrawnMembers,
    names: &[PathName],
    reads: &[Answered],
    at: &[Ref],
) -> Result<Option<Exported>, Produced<ExportSet>> {
    let mut undetermined: Option<Class> = None;
    for ((name, read), at) in names.iter().zip(reads).zip(at).rev() {
        let hidden = drawn.is_hidden(name);
        let entry = match read {
            Answered::Absent => continue,
            Answered::Failed => return Err(core_seam::blocked_by(at.clone())),
            Answered::PresenceUndetermined(class) if hidden => {
                undetermined.get_or_insert(*class);
                continue;
            }
            Answered::PresenceUndetermined(class) => Exported::Undefined(*class),
            Answered::Value(Value::Geometry(shape), _) if shape.selector_kind().is_none() => {
                Exported::Shape(shape.clone())
            }
            Answered::Undefined(undefined) => Exported::Undefined(undefined.class()),
            Answered::Value(..) | Answered::NotACell => {
                return Err(core_seam::failed(
                    ExportSetKind::ID,
                    &InstanceFailure::NotBuilt(Unbuilt::BodyIsNoShape),
                ));
            }
        };
        if hidden {
            return Ok(None);
        }
        return Ok(Some(match undetermined {
            Some(class) => Exported::Undefined(class),
            None => entry,
        }));
    }
    Ok(None)
}

/// The entries a shown sub adds: its `set`, read at `set_at`, each entry
/// placed by `placement`, the read of its placement cell and where that
/// is, where it is placed; or the answer that stops the set.
#[allow(
    clippy::result_large_err,
    reason = "the Err is the body's answer, returned at once by value as every helper here returns it"
)]
fn sub_entries(
    set: &Read<ExportSet>,
    set_at: &Ref,
    placement: Option<(&Answered, &Ref)>,
) -> Result<Vec<Exported>, Produced<ExportSet>> {
    let set = match set {
        Read::Value(set) => set,
        Read::Absent => return Ok(Vec::new()),
        Read::PresenceUndetermined(class) => return Ok(vec![Exported::Undefined(*class)]),
        Read::Failed => return Err(core_seam::blocked_by(set_at.clone())),
    };
    let Some((placement, placement_at)) = placement else {
        return Ok(set.entries().to_vec());
    };
    let undefined = match placement {
        Answered::Value(at, _) => {
            return set
                .entries()
                .iter()
                .map(|entry| placed(at, entry))
                .collect::<Result<_, _>>()
                .map_err(|unbuilt| {
                    core_seam::failed(ExportSetKind::ID, &InstanceFailure::NotBuilt(unbuilt))
                });
        }
        Answered::Undefined(undefined) => undefined.class(),
        Answered::PresenceUndetermined(class) => *class,
        Answered::Absent => return Ok(Vec::new()),
        Answered::Failed | Answered::NotACell => {
            return Err(core_seam::blocked_by(placement_at.clone()));
        }
    };
    Ok(vec![Exported::Undefined(undefined); set.entries().len()])
}

/// `entry` of a sub's set placed by the sub's placement `at`; an
/// undefined entry stays undefined.
fn placed(at: &Value, entry: &Exported) -> Result<Exported, Unbuilt> {
    match entry {
        Exported::Shape(shape) => match placing::placed(at, &Value::Geometry(shape.clone()))? {
            Value::Geometry(placed) => Ok(Exported::Shape(placed)),
            other => panic!("placing a shape gives a shape, not {other:?}"),
        },
        Exported::Undefined(class) => Ok(Exported::Undefined(*class)),
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{InstancePath, PathName};
    use reify_eval_core::{Failure, Outcome, Produced, Ref};
    use reify_ir::{GeometryDescription, Value};

    use reify_eval_source::MemberKind;

    use super::own_entry;
    use crate::core_seam::Answered;
    use crate::drawn_members::DrawnMembers;
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::host::{AnswerFailure, ExportedAnswer, Host, HostAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    const PEG: &str =
        "structure def Peg { param w : Length = 10mm  pub let body = box(w, w, w) }\n";

    /// Three bodies, the last the union of the other two.
    const TWO: &str = "structure def Two { let a = box(1mm, 1mm, 1mm)  \
                       let b = box(2mm, 2mm, 2mm)  let r = union(a, b) }\n";

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// The answers at `paths` of `source` loaded at the root `root`, asked
    /// in order on a fresh host.
    fn answers<const N: usize>(source: &str, root: &str, paths: [&str; N]) -> [HostAnswer; N] {
        answers_with(&MemberKinds::built(), source, root, paths)
    }

    /// The answers at `paths` of `source` loaded at the root `root` with
    /// `member_kinds`, asked in order on a fresh host.
    fn answers_with<const N: usize>(
        member_kinds: &MemberKinds,
        source: &str,
        root: &str,
        paths: [&str; N],
    ) -> [HostAnswer; N] {
        let mut host = Host::new();
        let loaded = host.load(
            &compiled(source),
            member_kinds,
            &[in_entry(root)],
            &Settings::default(),
        );
        paths.map(|at| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
    }

    /// The description a geometry member answered.
    fn shape(answer: &HostAnswer) -> GeometryDescription {
        match answer {
            HostAnswer::Value(Value::Geometry(description)) => description.clone(),
            other => panic!("a geometry member answers a description: {other:?}"),
        }
    }

    /// The value a placement cell answered.
    fn placement(answer: &HostAnswer) -> Value {
        match answer {
            HostAnswer::Value(value) => value.clone(),
            other => panic!("a placement cell answers a value: {other:?}"),
        }
    }

    /// `operand` placed by `at`, as a parent's read of a sub's body is.
    fn placed(at: &Value, operand: GeometryDescription) -> GeometryDescription {
        GeometryDescription::placed(at.clone(), operand).expect("a transform places a shape")
    }

    fn exported(descriptions: Vec<GeometryDescription>) -> HostAnswer {
        HostAnswer::ExportSet(
            descriptions
                .into_iter()
                .map(ExportedAnswer::Shape)
                .collect(),
        )
    }

    /// PRD 5.8 bullet 2: an instance exports its final body alone, the last
    /// in declaration order, as the old engine exports its last realization
    /// (`geometry_ops.rs::non_final_realization_indices`, esc-3905-277).
    #[test]
    fn the_export_set_holds_the_final_body_alone() {
        let [set, r] = answers(TWO, "Two", ["Two/export-set", "Two.r"]);
        assert_eq!(set, exported(vec![shape(&r)]));
    }

    /// The final body is taken aux ones included, then dropped if it is
    /// aux: the instance adds nothing of its own, and its subs still add
    /// theirs, placed.
    #[test]
    fn a_final_body_written_aux_leaves_nothing_of_the_instance_s_own() {
        let source = format!(
            "{PEG}structure def Scaffold {{ \
             sub p : Peg at transform3(orient_identity(), vec3(30mm, 0mm, 0mm))  \
             let a = box(1mm, 1mm, 1mm)  aux let b = union(a, box(2mm, 2mm, 2mm)) }}\n"
        );
        let [set, at_p, body] = answers(
            &source,
            "Scaffold",
            ["Scaffold/export-set", "Scaffold/at[p]", "Scaffold.p.body"],
        );
        assert_eq!(set, exported(vec![placed(&placement(&at_p), shape(&body))]));
    }

    /// An aux sub and a collection sub add nothing; a plain sub adds its
    /// own set.
    #[test]
    fn an_aux_sub_and_a_collection_sub_add_nothing() {
        let source = format!(
            "{PEG}structure def Rack {{ aux sub jig : Peg  sub pegs : List<Peg>  \
             constraint pegs.count == 2  sub one : Peg }}\n"
        );
        let [set, body] = answers(&source, "Rack", ["Rack/export-set", "Rack.one.body"]);
        assert_eq!(set, exported(vec![shape(&body)]));
    }

    /// A set two subs down is placed by each placement, the outermost one
    /// outermost, as a read of `self.c.b.body` is; the middle instance's own
    /// set is placed by the inner placement alone.
    #[test]
    fn a_set_two_subs_down_is_placed_by_each_placement_outermost_first() {
        let source = format!(
            "{PEG}structure def Pair {{ \
             sub b : Peg at transform3(orient_identity(), vec3(50mm, 0mm, 0mm)) }}\n\
             structure def Quad {{ \
             sub c : Pair at transform3(orient_identity(), vec3(0mm, 30mm, 0mm)) }}\n"
        );
        let [set, inner_set, at_c, at_b, body] = answers(
            &source,
            "Quad",
            [
                "Quad/export-set",
                "Quad.c/export-set",
                "Quad/at[c]",
                "Quad.c/at[b]",
                "Quad.c.b.body",
            ],
        );
        let inner = placed(&placement(&at_b), shape(&body));
        assert_eq!(inner_set, exported(vec![inner.clone()]));
        assert_eq!(set, exported(vec![placed(&placement(&at_c), inner)]));
    }

    /// The old engine picks the last realization that made a shape: a last
    /// body its guard leaves out is not the final one.
    #[test]
    fn a_last_body_its_guard_leaves_out_is_not_the_final_one() {
        let source = "structure def G { param shown : Bool = false  \
                      let first = box(1mm, 1mm, 1mm)  \
                      let last = box(2mm, 2mm, 2mm) where shown }\n";
        let [set, first] = answers(source, "G", ["G/export-set", "G.first"]);
        assert_eq!(set, exported(vec![shape(&first)]));
    }

    /// A final body that answers undefined, here of a root parameter given
    /// no value, is an undefined entry, never left out: an export answers
    /// undefined rather than write a file missing a solid.
    #[test]
    fn an_undefined_final_body_is_an_undefined_entry() {
        let source = "structure def U { param w : Length  let body = box(w, w, w) }\n";
        let [body, set] = answers(source, "U", ["U.body", "U/export-set"]);
        assert_eq!(
            body,
            HostAnswer::Value(Value::Undef),
            "the body is undefined"
        );
        match set {
            HostAnswer::ExportSet(entries) => assert!(
                matches!(entries.as_slice(), [ExportedAnswer::Undefined(_)]),
                "one undefined entry: {entries:?}"
            ),
            other => panic!("an export set: {other:?}"),
        }
    }

    /// A final body written `aux` whose presence is undetermined leaves
    /// the instance's own entry undetermined where, were it absent, an
    /// earlier body would be final and exported: the set answers one
    /// undefined entry, never nothing (rule 6, no silent omission).
    #[test]
    fn a_hidden_last_body_of_undetermined_presence_leaves_the_set_undefined() {
        let source = "structure def G { param shown : Bool  \
                      let a = box(1mm, 1mm, 1mm)  \
                      aux let b = box(2mm, 2mm, 2mm) where shown }\n";
        let [b, set] = answers(source, "G", ["G.b", "G/export-set"]);
        assert!(
            matches!(
                b,
                HostAnswer::Failed(AnswerFailure::PresenceUndetermined(_))
            ),
            "a root Bool given no value leaves the guard of `b` undetermined: {b:?}"
        );
        match set {
            HostAnswer::ExportSet(entries) => assert!(
                matches!(entries.as_slice(), [ExportedAnswer::Undefined(_)]),
                "one undefined entry: {entries:?}"
            ),
            other => panic!("an export set: {other:?}"),
        }
    }

    /// A body's read that failed blocks the set whatever the body's mark:
    /// a failure is never hidden by the aux drop (rule 6). With the cell
    /// row emptied the parameter `w` fails, and so does `b`, which reads
    /// it, while `/bodies`, which reads no value, still lists both.
    #[test]
    fn a_hidden_last_body_whose_read_failed_blocks_the_set() {
        let source = "structure def F { param w : Length = 2mm  \
                      let a = box(1mm, 1mm, 1mm)  aux let b = box(w, w, w) }\n";
        let emptied = MemberKinds::built().without_row(MemberKind::Cell);
        let [bodies, b, set] =
            answers_with(&emptied, source, "F", ["F/bodies", "F.b", "F/export-set"]);
        assert_eq!(
            bodies,
            HostAnswer::Bodies(vec!["a".to_string(), "b".to_string()]),
            "`/bodies` reads no value, so lists both"
        );
        assert_eq!(
            b,
            HostAnswer::Failed(AnswerFailure::Blocked),
            "`b` reads `w`, a cell with no kind"
        );
        assert_eq!(set, HostAnswer::Failed(AnswerFailure::Blocked));
    }

    /// A final body whose value is defined and no shape, or that is no
    /// cell, breaks the bodies rule, and is answered `BodyIsNoShape`
    /// whatever its mark: the aux drop hides no breach.
    #[test]
    fn a_final_body_that_is_no_shape_fails_whatever_its_mark() {
        let b = PathName::new("b").expect("an identifier");
        let at = [Ref::binding("instance")];
        let breach = InstanceFailure::NotBuilt(Unbuilt::BodyIsNoShape).code();
        for drawn in [
            DrawnMembers::hiding(Vec::new()),
            DrawnMembers::hiding(vec![b.clone()]),
        ] {
            for read in [Answered::Value(Value::Int(1), None), Answered::NotACell] {
                let answered = own_entry(
                    &drawn,
                    std::slice::from_ref(&b),
                    std::slice::from_ref(&read),
                    &at,
                );
                assert!(
                    matches!(
                        &answered,
                        Err(Produced::Deterministic(Outcome::Failure(Failure::Described {
                            code,
                            ..
                        }))) if *code == breach
                    ),
                    "{read:?} of `b`, written aux: {}, answers BodyIsNoShape",
                    drawn.is_hidden(&b)
                );
            }
        }
    }

    /// A final body written `aux` whose presence is undetermined adds
    /// nothing where, were it absent, the final body would be aux too:
    /// either way the instance adds nothing of its own, so the set is
    /// empty, not undefined.
    #[test]
    fn a_hidden_last_body_of_undetermined_presence_with_nothing_shown_before_it_adds_nothing() {
        let source = "structure def H { param shown : Bool  \
                      aux let a = box(1mm, 1mm, 1mm)  \
                      aux let b = box(2mm, 2mm, 2mm) where shown }\n";
        let [set] = answers(source, "H", ["H/export-set"]);
        assert_eq!(set, exported(vec![]));
    }

    /// The entries of `answer`, an export set.
    fn entries(answer: HostAnswer) -> Vec<ExportedAnswer> {
        match answer {
            HostAnswer::ExportSet(entries) => entries,
            other => panic!("an export set: {other:?}"),
        }
    }

    /// A sub's set placed by a placement that answers undefined, here read
    /// from a root parameter given no value, is undefined entry for entry,
    /// never left out (rule 6).
    #[test]
    fn a_sub_s_set_under_an_undefined_placement_is_undefined_entry_for_entry() {
        let source = format!(
            "{PEG}structure def U {{ param x : Length  \
             sub u : Peg at transform3(orient_identity(), vec3(x, 0mm, 0mm)) }}\n"
        );
        let [own, set] = answers(&source, "U", ["U.u/export-set", "U/export-set"]);
        assert!(
            matches!(entries(own).as_slice(), [ExportedAnswer::Shape(_)]),
            "the sub's own set holds its body"
        );
        let set = entries(set);
        assert!(
            matches!(set.as_slice(), [ExportedAnswer::Undefined(_)]),
            "one undefined entry: {set:?}"
        );
    }

    /// A sub whose presence is undetermined, here under the guard of a root
    /// `Bool` given no value, adds one undefined entry, never nothing
    /// (rule 6).
    #[test]
    fn a_sub_of_undetermined_presence_adds_one_undefined_entry() {
        let source =
            format!("{PEG}structure def S {{ param shown : Bool  sub s : Peg where shown }}\n");
        let [set] = answers(&source, "S", ["S/export-set"]);
        let set = entries(set);
        assert!(
            matches!(set.as_slice(), [ExportedAnswer::Undefined(_)]),
            "one undefined entry: {set:?}"
        );
    }

    /// A sub's set that failed blocks its declarer's: with the cell row
    /// emptied the body of `p` fails, so `p`'s own set does.
    #[test]
    fn a_sub_s_set_that_failed_blocks_the_set() {
        let source = format!("{PEG}structure def H {{ sub p : Peg }}\n");
        let emptied = MemberKinds::built().without_row(MemberKind::Cell);
        let [own, set] = answers_with(&emptied, &source, "H", ["H.p/export-set", "H/export-set"]);
        assert_eq!(
            own,
            HostAnswer::Failed(AnswerFailure::Blocked),
            "the body of `p` reads `w`, a cell with no kind"
        );
        assert_eq!(set, HostAnswer::Failed(AnswerFailure::Blocked));
    }

    /// A placement cell that failed blocks the set: the sub's set cannot
    /// be placed without it. With the cell row emptied the parameter `x`
    /// fails, and so does the placement of `e`, which reads it, while `e`,
    /// an instance with no member, exports nothing.
    #[test]
    fn a_failed_placement_blocks_the_set() {
        let source = "structure def E { }\n\
                      structure def P { param x : Length = 5mm  \
                      sub e : E at transform3(orient_identity(), vec3(x, 0mm, 0mm)) }\n";
        let emptied = MemberKinds::built().without_row(MemberKind::Cell);
        let [at_e, own, set] = answers_with(
            &emptied,
            source,
            "P",
            ["P/at[e]", "P.e/export-set", "P/export-set"],
        );
        assert_eq!(
            at_e,
            HostAnswer::Failed(AnswerFailure::Blocked),
            "the placement of `e` reads `x`, a cell with no kind"
        );
        assert_eq!(own, exported(vec![]), "`e` exports nothing");
        assert_eq!(set, HostAnswer::Failed(AnswerFailure::Blocked));
    }

    /// Rule 3: an instance's set answers the same wherever the instance is,
    /// as a root and as an unplaced sub.
    #[test]
    fn the_export_set_answers_the_same_at_a_second_place() {
        let source = format!("{TWO}structure def Holder {{ sub r : Two }}\n");
        let [as_root] = answers(&source, "Two", ["Two/export-set"]);
        let [as_sub] = answers(&source, "Holder", ["Holder.r/export-set"]);
        assert_eq!(as_root, as_sub);
    }
}
