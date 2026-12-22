//! Which members of an instance are bodies (docs/prds/geometry-on-the-core.md
//! 5.5): a body is drawn and exported where it is made, so a geometry member
//! is a body of its instance when its description's root operation is made
//! there. Each instance lists its bodies at its fixed child `/bodies`, of
//! the kind here, which the display list and the export set read (leaf ι,
//! #12303).
//!
//! The rule is static, from the instance's declared members and the units
//! they evaluate, and never reads a value. A geometry member is a body when
//! its value is a shape, so a selector, a feature and a list are none; when
//! it is evaluated from its own definition's unit,
//! its `let` or its parameter's default taken, for each declaration of its
//! name ([`candidates`]); and when that unit is no bare read
//! ([`is_no_bare_read`]): not a tree every path of which ends in a
//! `ValueRef`, a `CrossSubGeometryRef` or a member read, so a read of
//! another member, of another instance's body or of a member of a value is
//! none, and so is an index into such a read (`let first = parts[0]` of a
//! list handed down) or a conditional or match whose every arm is one. A parameter given an argument its declarer
//! wrote, or made or opened with one, is no body of its instance: its shape
//! is made where the argument is written (Q22). Neither is a parameter
//! defaulted to a bare read (`param b : Solid = a`).
//!
//! Whether a member is a shape is told by its table type, by exclusion
//! (`member_evaluation.rs`, `is_a_shape`): the expression compiler types a
//! geometry built-in's call as a dimensionless placeholder, in the unit's
//! tree and in the table's type of an untyped `let`.
//!
//! The instance declares `/bodies` holding its candidates as a constant,
//! each bound its units, which the kind reads, so the instance itself reads
//! no unit and an edit to a geometry member's unit re-runs only its
//! `/bodies`. Only the definition's own table is listed, never what is
//! written in braces.
//!
//! Two shapes are made in an instance and listed by none, under this rule:
//! one made by a geometry call written as an argument for a sub
//! (`sub p : Part { given = box(3mm, 3mm, 3mm) }`), which is no member of
//! the declarer's table and no body of the sub it is given to; and one held
//! in a member whose value is a list, a set, a keyed value or an option
//! (`let parts = [box(w, w, w)]`), since only a member whose value is a
//! shape is a candidate. Leaf ι (#12303) settled it: neither set draws
//! them. A shape written as an argument for a sub is no body of any
//! instance (Q22), and reaches the sets through the body that consumes it
//! (`difference(block, mate)`). A list or an option has no one description
//! to draw or export, and its shapes reach the sets through the body that
//! consumes them (`union_all(parts)`). The two sets are
//! [`crate::display_list`] and [`crate::export_set`].

use reify_core::PathName;
use reify_eval_core::{
    Binding, Cx, Declaration, Hash128, Input, InputKey, Kind, KindId, Produced, Ref,
};
use reify_eval_source::Unit;
use reify_ir::{CompiledExpr, CompiledExprKind, Value};

use crate::content::content_of;
use crate::core_seam;
use crate::kind_ids;
use crate::member_evaluation::DeclaredMember;

/// The binding of the candidates an instance's `/bodies` is handed, a
/// constant ([`Listed`]).
const BODY_CANDIDATES: &str = "body_candidates";

/// The name of the binding of the `k`th unit, in order, of the candidates
/// an instance's `/bodies` is handed. Built here alone, and never parsed
/// back.
fn body_unit(k: usize) -> String {
    format!("body_unit[{k}]")
}

/// The list of its declarer's bodies, handed `candidates`, the declarer's
/// geometry members evaluated from its own definition's units, as a
/// constant, and bound each of their units in order, which it reads.
pub(crate) fn declaration(candidates: &[Candidate]) -> Declaration {
    let listed = Listed::of(candidates);
    let declaration = Declaration::new(kind_ids::BODIES).bind(
        BODY_CANDIDATES,
        Binding::Constant(Input::of(listed.clone(), listed.content())),
    );
    candidates
        .iter()
        .flat_map(|candidate| &candidate.units)
        .enumerate()
        .fold(declaration, |declaration, (k, unit)| {
            declaration.bind(body_unit(k), Binding::Input(unit.clone()))
        })
}

/// A geometry member that is a body where its units are no bare read: its
/// name and the unit of each declaration of its name, in table order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Candidate {
    name: PathName,
    units: Vec<InputKey>,
}

/// The candidates among `members`, an instance's own declared members, in
/// declaration order: each geometry member whose value is a shape,
/// evaluated from its own definition's unit, for every declaration of its
/// name.
pub(crate) fn candidates(members: &[DeclaredMember]) -> Vec<Candidate> {
    members
        .iter()
        .filter_map(|member| {
            Some(Candidate {
                name: member.name().clone(),
                units: member.own_shape_units()?,
            })
        })
        .collect()
}

/// What `/bodies` is handed: each candidate's name and how many of its
/// units, bound in order, are its ([`body_unit`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Listed(Vec<(PathName, usize)>);

impl Listed {
    fn of(candidates: &[Candidate]) -> Self {
        Self(
            candidates
                .iter()
                .map(|candidate| (candidate.name.clone(), candidate.units.len()))
                .collect(),
        )
    }

    fn content(&self) -> Hash128 {
        content_of(self)
    }
}

/// Whether `unit`'s tree is no bare read ([`is_bare_read`]).
fn is_no_bare_read(unit: &Unit) -> bool {
    !is_bare_read(&unit.tree)
}

/// Whether every path to `tree`'s value ends in a read, so its shape is
/// made elsewhere (Q22): a read of a value cell (`ValueRef`), of another
/// instance's geometry (`CrossSubGeometryRef`), or of a member of a value
/// (an index by a string literal); an index, by any index, into a read
/// (`parts[0]` of a list handed down); a list or set literal of reads,
/// which such an index may take an element of; and a conditional or a
/// match whose every arm is a read. Anything else, a geometry call above
/// all, may make its shape here, and the member is a body.
fn is_bare_read(tree: &CompiledExpr) -> bool {
    match &tree.kind {
        CompiledExprKind::ValueRef(_) | CompiledExprKind::CrossSubGeometryRef(_) => true,
        CompiledExprKind::IndexAccess { object, index } => {
            matches!(index.kind, CompiledExprKind::Literal(Value::String(_)))
                || is_bare_read(object)
        }
        CompiledExprKind::ListLiteral(elements) | CompiledExprKind::SetLiteral(elements) => {
            elements.iter().all(is_bare_read)
        }
        CompiledExprKind::Conditional {
            then_branch,
            else_branch,
            ..
        } => is_bare_read(then_branch) && is_bare_read(else_branch),
        CompiledExprKind::Match { arms, .. } => arms.iter().all(|arm| is_bare_read(&arm.body)),
        _ => false,
    }
}

/// An instance's members that are bodies, in declaration order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Bodies(Vec<PathName>);

impl Bodies {
    /// The names of the bodies, in declaration order.
    pub(crate) fn names(&self) -> &[PathName] {
        &self.0
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

/// The kind of an instance's `/bodies`: each candidate it is handed none
/// of whose units is a bare read.
pub(crate) struct BodiesKind;

impl Kind for BodiesKind {
    type Out = Bodies;
    const ID: KindId = kind_ids::BODIES;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Bodies> {
        let listed = match core_seam::need::<Listed, _>(cx, &Ref::binding(BODY_CANDIDATES)).await {
            Ok(listed) => listed,
            Err(answered) => return answered,
        };
        let mut bodies = Vec::new();
        let mut next = 0;
        for (name, count) in &listed.0 {
            let mut body = true;
            for k in next..next + count {
                match core_seam::need::<Unit, _>(cx, &Ref::binding(body_unit(k))).await {
                    Ok(unit) => body &= is_no_bare_read(&unit),
                    Err(answered) => return answered,
                }
            }
            next += count;
            if body {
                bodies.push(name.clone());
            }
        }
        core_seam::value(Bodies(bodies))
    }

    fn content(out: &Bodies) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &Bodies) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.0.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;

    use crate::host::{Host, HostAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    /// PRD 5.5's cases: a parameter given by argument (`given`), a
    /// parameter whose default is a geometry call (`geometry`), a parameter
    /// defaulted to another member (`b`), a sub (`s`), a `let` of a call
    /// (`a`, `r`), a read of a sub's body (`g`), a read of another member
    /// (`alias`) and a selector (`f`). `Given` writes an argument for
    /// `given`; `Both` for `given` and `geometry`. `Holder` declares a sub
    /// and writes no argument.
    const SOURCE: &str = "structure def Sub { pub let body = box(1mm, 1mm, 1mm) }\n\
                          structure def Part { param given : Solid  \
                          param geometry : Solid = difference(box(4mm, 4mm, 4mm), box(1mm, 1mm, 1mm))  \
                          param b : Solid = a  sub s : Sub  let a = box(2mm, 2mm, 2mm)  \
                          let r = union(a, geometry)  let g = self.s.body  let alias = a  \
                          let f = face(a, \"root\") }\n\
                          structure def Given { sub p : Part { given = box(3mm, 3mm, 3mm) } }\n\
                          structure def Both { sub p : Part { given = box(3mm, 3mm, 3mm)  \
                          geometry = box(5mm, 5mm, 5mm) } }\n\
                          structure def Holder { sub s : Sub }\n";

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// The answers at `paths` of `SOURCE` loaded with a root at each of
    /// `roots`, asked in order on a fresh host.
    fn answers(roots: &[&str], paths: &[&str]) -> Vec<HostAnswer> {
        let mut host = Host::new();
        let roots: Vec<_> = roots.iter().map(|root| in_entry(root)).collect();
        let loaded = host.load(
            &compiled(SOURCE),
            &MemberKinds::built(),
            &roots,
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

    fn bodies(names: &[&str]) -> HostAnswer {
        HostAnswer::Bodies(names.iter().map(|name| (*name).to_string()).collect())
    }

    /// Where `geometry` takes its default, a geometry call, it is a body,
    /// beside the `let`s of calls `a` and `r`, in declaration order; a
    /// parameter given by argument, one defaulted to another member, a read
    /// of a sub's body or of another member, and a selector are not.
    #[test]
    fn a_parameter_defaulted_to_a_call_and_the_lets_of_calls_are_bodies() {
        assert_eq!(
            answers(&["Given"], &["Given.p/bodies"]),
            [bodies(&["geometry", "a", "r"])]
        );
    }

    /// Where `geometry` is given an argument, it is no body of `Part`: the
    /// shape is made where its argument is written.
    #[test]
    fn a_parameter_given_an_argument_is_no_body() {
        assert_eq!(
            answers(&["Both"], &["Both.p/bodies"]),
            [bodies(&["a", "r"])]
        );
    }

    /// The plate's shape handed down to `h`, as a list and as a parameter,
    /// is a body of the plate alone (Q22): an element of the list by an
    /// integer index, a conditional between two reads and a read are none
    /// of `h`'s bodies.
    #[test]
    fn an_element_of_a_list_handed_down_and_a_conditional_of_reads_are_no_bodies() {
        const HANDED: &str = "structure def Plate { pub let body = box(100mm, 100mm, 5mm) }\n\
                              structure def Holder { param parts : List<Solid>  param given : Solid  \
                              param flag : Bool = true  let first = parts[0]  \
                              let c = if flag then given else given  let alias = given  \
                              let own = box(1mm, 1mm, 1mm) }\n\
                              structure def Pair { sub plate : Plate  \
                              sub h : Holder { parts = [self.plate.body]  given = self.plate.body } }\n";
        let mut host = Host::new();
        let loaded = host.load(
            &compiled(HANDED),
            &MemberKinds::built(),
            &[in_entry("Pair")],
            &Settings::default(),
        );
        let answers: Vec<_> = ["Pair.h/bodies", "Pair.plate/bodies"]
            .iter()
            .map(|at| {
                host.answer(&loaded, &path(at))
                    .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
            })
            .collect();
        assert_eq!(answers, [bodies(&["own"]), bodies(&["body"])]);
    }

    /// A sub's body is its own instance's, and an instance with no geometry
    /// member of its own, writing no argument, lists none. Whether a
    /// declarer lists a shape it writes as an argument is ι's (#12303), so
    /// the declarer here writes none.
    #[test]
    fn a_sub_s_body_is_listed_by_the_sub_and_not_by_its_declarer() {
        assert_eq!(
            answers(&["Holder"], &["Holder.s/bodies", "Holder/bodies"]),
            [bodies(&["body"]), bodies(&[])]
        );
        assert_eq!(
            answers(&["Given"], &["Given.p.s/bodies"]),
            [bodies(&["body"])]
        );
    }
}
