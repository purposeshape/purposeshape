//! The tolerance class (docs/prds/geometry-on-the-core.md 5.5, Q6; D9,
//! D10): the length a `#precision` writes, which a kind that tessellates
//! reads. Each instance answers its class at its fixed child `/tolerance`,
//! of the kind here, so the corpus can observe it and a reader can bind it.
//!
//! An instance's class is its definition's own, where its body writes a
//! block-level `#precision`; else the class it is given by its binding
//! [`TOLERANCE`]. A root is given its module's class, or the
//! default ([`ToleranceClass::DEFAULT`]), as a constant; a sub, a
//! collection's element, a connector and a purpose instance its declarer's
//! class, the node `/tolerance` of the instance that declares it; a made
//! or an opened instance the class of the instance whose unit makes or
//! opens it, passed on through that node's own binding. So the class flows
//! down to every instance below one that writes its own.
//!
//! Only the kinds that read the class are keyed by it: this kind, and a
//! geometry member's `mesh`, which is passed its instance's `/tolerance`. No
//! instance and no cell reads it, and no cell's declaration holds it: a
//! node declared by an instance is bound the place of that instance's
//! `/tolerance`, and a node declared by another node is passed its
//! declarer's binding ([`crate::declarations::UnitPlace`]).

use std::hash::{Hash, Hasher};

use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
use reify_eval_source::{Definition, PrecisionLength};
use reify_ir::Value;

use crate::content::content_of;
use crate::core_seam;
use crate::kind_ids;

/// The tolerance class a node is given (docs/prds/geometry-on-the-core.md
/// 5.5, Q6). On an instance, the class it takes where its definition writes
/// none: a root's module class or the default, a constant; a sub's,
/// collection's, connector's or purpose instance's declarer's `/tolerance`;
/// a made or opened instance's maker's, passed on. On any other node, the
/// class of the instance it belongs to: that instance's `/tolerance`, or,
/// declared by another node, its declarer's, passed on. No kind but the
/// ones that read the class reads it.
pub(crate) const TOLERANCE: &str = "tolerance";
/// The class an instance's definition's own body writes, if any: the
/// snapshot input its `/tolerance` reads
/// ([`crate::declarations::own_tolerance_key`]).
pub(crate) const OWN_TOLERANCE: &str = "own_tolerance";

/// A tolerance class: the length a `#precision` writes, in SI metres. Two
/// are equal when their bits are (D10), so a class is never rounded and
/// equal classes key equal results.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ToleranceClass(f64);

impl ToleranceClass {
    /// The class of a root whose module writes no `#precision`: 0.1 mm.
    /// The old engine's `Engine::DEFAULT_TESSELLATION_TOLERANCE` holds it
    /// too: two homes until the switch (#10551).
    pub(crate) const DEFAULT: ToleranceClass = ToleranceClass(1e-4);

    /// The class `length`, as a `#precision` writes it.
    pub(crate) fn written(length: PrecisionLength) -> Self {
        Self(length.metres())
    }

    /// The class of `definition`'s own body's `#precision`, if it writes
    /// one.
    pub(crate) fn own(definition: &Definition) -> Option<Self> {
        definition.own_precision.map(Self::written)
    }

    /// The class of a root of `definition`: its module's, else the
    /// default. The root's own, where its body writes one, is applied below
    /// it, at its `/tolerance`, as for every instance.
    pub(crate) fn of_module(definition: &Definition) -> Self {
        definition
            .module_precision
            .map_or(Self::DEFAULT, Self::written)
    }

    /// The class as a value: its length.
    pub(crate) fn value(self) -> Value {
        Value::length(self.0)
    }

    pub(crate) fn content(self) -> Hash128 {
        content_of(&self)
    }
}

impl PartialEq for ToleranceClass {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for ToleranceClass {}

impl Hash for ToleranceClass {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// The class a definition's own body writes, if any: the snapshot input
/// each definition is given ([`crate::declarations::own_tolerance_key`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct OwnClass(pub(crate) Option<ToleranceClass>);

impl OwnClass {
    pub(crate) fn content(self) -> Hash128 {
        content_of(&self)
    }
}

/// The kind of an instance's `/tolerance`: its definition's own class,
/// where its body writes one, else the class the instance is given.
pub(crate) struct ToleranceClassKind;

impl Kind for ToleranceClassKind {
    type Out = ToleranceClass;
    const ID: KindId = kind_ids::TOLERANCE_CLASS;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<ToleranceClass> {
        let own = match core_seam::need::<OwnClass, _>(cx, &Ref::binding(OWN_TOLERANCE)).await {
            Ok(own) => *own,
            Err(answered) => return answered,
        };
        if let OwnClass(Some(own)) = own {
            return core_seam::value(own);
        }
        match core_seam::need::<ToleranceClass, _>(cx, &Ref::binding(TOLERANCE)).await {
            Ok(given) => core_seam::passed_on(given),
            Err(answered) => answered,
        }
    }

    fn content(out: &ToleranceClass) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &ToleranceClass) -> u64 {
        u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_ir::Value;

    use crate::host::{Host, HostAnswer, Loaded, Settings};
    use crate::kind_ids;
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    /// Scenario G4's source: a module class, a definition writing its own,
    /// a sub below it, and a made instance in it.
    const SOURCE: &str = "#precision(0.05mm)\n\
                          structure def Fine { #precision(0.5mm)  sub leaf : Leaf  \
                          let made = Leaf() }\n\
                          structure def Leaf { let body = box(1mm, 1mm, 1mm) }\n\
                          structure def Top { sub f : Fine  sub l : Leaf }\n";

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// `source` loaded on `host` with a root at each of `roots`.
    fn loaded(host: &mut Host, source: &str, roots: &[&str]) -> Loaded {
        let roots: Vec<_> = roots.iter().map(|root| in_entry(root)).collect();
        host.load(
            &compiled(source),
            &MemberKinds::built(),
            &roots,
            &Settings::default(),
        )
    }

    /// The answers at `paths` of `source` loaded with a root at each of
    /// `roots`, asked in order on a fresh host.
    fn answers(source: &str, roots: &[&str], paths: &[&str]) -> Vec<HostAnswer> {
        let mut host = Host::new();
        let loaded = loaded(&mut host, source, roots);
        paths
            .iter()
            .map(|at| {
                host.answer(&loaded, &path(at))
                    .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
            })
            .collect()
    }

    /// The answer of a class of `metres` SI metres.
    fn class(metres: f64) -> HostAnswer {
        HostAnswer::Value(Value::length(metres))
    }

    /// A root takes its module's class, and an instance below with no
    /// `#precision` of its own takes its declarer's: `Top`, `Top.l` and the
    /// root `Leaf` answer the module's 0.05 mm.
    #[test]
    fn a_root_takes_its_module_s_class_and_a_sub_its_declarer_s() {
        let answered = answers(
            SOURCE,
            &["Top", "Leaf"],
            &["Top/tolerance", "Top.l/tolerance", "Leaf/tolerance"],
        );
        assert_eq!(answered, [class(5e-5), class(5e-5), class(5e-5)]);
    }

    /// A definition writing its own `#precision` sets the class of its
    /// instances and of every instance below: `Top.f` and `Top.f.leaf`
    /// answer 0.5 mm.
    #[test]
    fn a_definition_s_own_precision_overrides_and_flows_below() {
        let answered = answers(
            SOURCE,
            &["Top"],
            &["Top.f/tolerance", "Top.f.leaf/tolerance"],
        );
        assert_eq!(answered, [class(5e-4), class(5e-4)]);
    }

    /// A made instance takes the class of the instance whose text makes
    /// it, and an opened one the class of the place it is opened at: `Fine`'s
    /// `made`, in `Top.f`, makes and opens a `Leaf` at 0.5 mm.
    #[test]
    fn a_made_or_opened_instance_takes_its_maker_s_class() {
        let answered = answers(
            SOURCE,
            &["Top"],
            &["Top.f.made/made[0]/tolerance", "Top.f.made/open/tolerance"],
        );
        assert_eq!(answered, [class(5e-4), class(5e-4)]);
    }

    /// A root of a module with no `#precision` takes the default, 0.1 mm,
    /// and so does every instance below it.
    #[test]
    fn a_root_of_a_module_with_no_precision_takes_the_default() {
        let answered = answers(
            "structure def Leaf { let body = box(1mm, 1mm, 1mm) }\n\
             structure def Top { sub l : Leaf }\n",
            &["Top"],
            &["Top/tolerance", "Top.l/tolerance"],
        );
        assert_eq!(answered, [class(1e-4), class(1e-4)]);
    }

    /// A keyed collection's element takes its declarer's class, through
    /// the collection, and a purpose instance its applier's, or its own
    /// where the purpose's body writes one: below `Fine`'s 0.5 mm, the
    /// element `intake` and the purpose `plain` answer 0.5 mm, and the
    /// purpose `strict`, writing `#precision(0.2mm)`, 0.2 mm.
    #[test]
    fn an_element_and_a_purpose_instance_take_their_declarer_s_class_or_their_own() {
        let answered = answers(
            "#precision(0.05mm)\n\
             purpose strict(subject : Structure) { #precision(0.2mm)  constraint subject.w >= 1mm }\n\
             purpose plain(subject : Structure) { constraint subject.w >= 1mm }\n\
             structure def Vent { param w : Length = 2mm }\n\
             structure def Fine { #precision(0.5mm)  param w : Length = 2mm  \
             sub vents : Keyed<Vent> { \"intake\" => { w = 6mm } }  \
             purpose strict(self)  purpose plain(self) }\n\
             structure def Top { sub f : Fine }\n",
            &["Top"],
            &[
                "Top.f.vents[\"intake\"]/tolerance",
                "Top.f/purpose[0]/tolerance",
                "Top.f/purpose[1]/tolerance",
            ],
        );
        assert_eq!(answered, [class(5e-4), class(2e-4), class(5e-4)]);
    }

    /// The answer does not depend on the order things are asked in.
    #[test]
    fn the_class_answers_alike_in_either_order_of_asking() {
        let paths = [
            "Top/tolerance",
            "Top.f/tolerance",
            "Top.f.leaf/tolerance",
            "Top.f.made/made[0]/tolerance",
            "Top.l/tolerance",
        ];
        let in_order = answers(SOURCE, &["Top"], &paths);
        let mut reversed: Vec<&str> = paths.to_vec();
        reversed.reverse();
        let mut backwards = answers(SOURCE, &["Top"], &reversed);
        backwards.reverse();
        assert_eq!(in_order, backwards);
    }

    /// A cell's declaration holds no class value: only kinds that read the
    /// class are keyed by it. `Leaf`'s cell `w` at `Top.l`, of the module's
    /// class, and at `Top.f.leaf`, of `Fine`'s, is declared alike and reads
    /// alike, so the core runs its body once for both; each instance still
    /// answers its own class.
    #[test]
    fn a_cell_holds_no_class_so_two_classes_share_its_body() {
        const SOURCE: &str = "#precision(0.05mm)\n\
                              structure def Leaf { param w : Length = 1mm }\n\
                              structure def Fine { #precision(0.5mm)  sub leaf : Leaf }\n\
                              structure def Top { sub f : Fine  sub l : Leaf }\n";
        let mut host = Host::new();
        let loaded = loaded(&mut host, SOURCE, &["Top"]);
        let before = host.body_runs();
        let l = host.answer(&loaded, &path("Top.l.w"));
        let leaf = host.answer(&loaded, &path("Top.f.leaf.w"));
        assert_eq!(l, leaf, "`Top.l.w` and `Top.f.leaf.w`");
        assert!(
            matches!(&l, Ok(HostAnswer::Value(Value::Scalar { .. }))),
            "`Top.l.w` answers its default: {l:?}"
        );
        assert_eq!(
            host.body_runs().since(&before).of_kind(kind_ids::CELL.0),
            1,
            "the cell's body runs once for both places"
        );
        assert_eq!(
            [
                host.answer(&loaded, &path("Top.l/tolerance")),
                host.answer(&loaded, &path("Top.f.leaf/tolerance")),
            ],
            [Ok(class(5e-5)), Ok(class(5e-4))]
        );
    }
}
