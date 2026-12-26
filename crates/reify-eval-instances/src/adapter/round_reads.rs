//! The places an expression's rounds read are the places one pass given
//! every answer at once reads: every read, make and open any round asks,
//! all of which count toward what the unit depended on. A round that meets
//! a stand-in enters no arm, quantifier body or call it waits on (rule A of
//! [`super::rounds`]). Each construct is a named case; a construct that
//! reads more under a stand-in fails its own test.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use reify_core::{CallChain, DimensionVector, PathName, ValueCellId};
use reify_eval_core::Ref;
use reify_eval_source::Unit;
use reify_expr::{
    CallRequest, CellRead, EvalContext, Evaluated, MadeAt, MakeRequest, OpenRequest, PendingReader,
    UncalledFunction, eval_expr_or_pending,
};
use reify_ir::{Value, ValueMap};

use super::make::Make;
use super::open::Open;
use super::reader::core_ref;
use super::rounds::{Next, Rounds};
use crate::cause::Class;
use crate::core_seam::Answered;
use crate::declarations::INSTANCE;
use crate::structure_value::StructureValue;
use crate::test_support::{compiled, in_entry, member_step, member_unit};

/// One `let` of `S` per case, named for its construct, over `S`'s
/// parameters and the helpers beside it.
const SOURCE: &str = concat!(
    "enum Outline { Round { radius: Length }, Bare }\n",
    "structure def Plate { param t : Length  pub let w = t * 2 }\n",
    "fn mk(t : Length) -> Plate { Plate(t: t) }\n",
    "fn width(p : Plate) -> Length { p.w }\n",
    "structure def S {\n",
    "  param flag : Bool  param side : Bool\n",
    "  param a : Length  param b : Length  param lo : Length\n",
    "  param xs : List<Length>  param o : Outline\n",
    "  let if_takes_one_arm = if flag then a else b\n",
    "  let match_binds_a_variant_payload = match o { Round { radius: r } => r + a, Bare => b }\n",
    "  let and_reads_its_decided_right_operand = flag and (if side then a > lo else b > lo)\n",
    "  let or_reads_its_decided_right_operand = flag or (if side then a > lo else b > lo)\n",
    "  let implies_reads_its_decided_right_operand = \
     flag implies (if side then a > lo else b > lo)\n",
    "  let forall_over_a_list = forall i in [1, 2]: if flag then i * a > lo else b > lo\n",
    "  let exists_over_a_pending_collection = exists x in xs: x > lo\n",
    "  let exists_over_a_set_opens_each_element = \
     exists p in set{Plate(t: a), Plate(t: b)}: p.w > lo\n",
    "  let user_function_with_a_pending_argument = width(if flag then mk(a) else mk(b))\n",
    "  let method_call_on_a_pending_receiver = if xs.count > 1 then a else b\n",
    "  let constructor_call_with_a_pending_argument = Plate(t: if flag then a else b)\n",
    "  let member_read_opens_a_made_instance = Plate(t: if flag then a else b).w\n",
    "}\n",
);

/// The most needs a case's rounds may take before the harness calls them
/// unending.
const MAX_NEEDS: usize = 20;

/// The answers to every read, make and open of a case: `S`'s parameters,
/// and what each made instance and each opened member is.
#[derive(Debug)]
struct World {
    name: &'static str,
    flag: bool,
    side: bool,
    a: f64,
    b: f64,
    lo: f64,
    xs: Vec<f64>,
    /// `Round { radius }` where present, else `Bare`.
    o: Option<f64>,
    /// Each chain a plate has been made at, numbered in the order the world
    /// was first shown it. One world answers a case's rounds and then its
    /// full pass, so both are given the same plate at a chain.
    plates: RefCell<BTreeMap<CallChain, usize>>,
}

impl World {
    /// Every branch taken the first way.
    fn first() -> Self {
        Self {
            name: "W1",
            flag: true,
            side: true,
            a: 2.0,
            b: 5.0,
            lo: 1.0,
            xs: vec![1.0, 3.0],
            o: Some(2.0),
            plates: RefCell::default(),
        }
    }

    /// Every branch taken the other way.
    fn second() -> Self {
        Self {
            name: "W2",
            flag: false,
            side: false,
            a: 2.0,
            b: 5.0,
            lo: 1.0,
            xs: vec![4.0],
            o: None,
            plates: RefCell::default(),
        }
    }

    /// The answer to a read of the own member at `at`.
    fn read(&self, at: &Ref) -> Value {
        let outline = match self.o {
            Some(radius) => Value::Enum {
                type_name: "Outline".to_owned(),
                variant: "Round".to_owned(),
                payload: vec![("radius".to_owned(), length(radius))],
            },
            None => Value::Enum {
                type_name: "Outline".to_owned(),
                variant: "Bare".to_owned(),
                payload: Vec::new(),
            },
        };
        let parameters = [
            ("flag", Value::Bool(self.flag)),
            ("side", Value::Bool(self.side)),
            ("a", length(self.a)),
            ("b", length(self.b)),
            ("lo", length(self.lo)),
            (
                "xs",
                Value::List(self.xs.iter().copied().map(length).collect()),
            ),
            ("o", outline),
        ];
        parameters
            .into_iter()
            .find(|(name, _)| own(name) == *at)
            .map(|(_, value)| value)
            .unwrap_or_else(|| panic!("{} answers only `S`'s parameters, not {at:?}", self.name))
    }

    /// The value of the plate made at `chain`. Its thickness is the
    /// chain's number, so plates made at distinct chains are distinct
    /// values, and a set of them never collapses to fewer elements.
    fn made(&self, chain: &CallChain) -> Value {
        let mut plates = self.plates.borrow_mut();
        let next = plates.len();
        let number = *plates.entry(chain.clone()).or_insert(next);
        let t = PathName::new("t").expect("an identifier");
        StructureValue::new(in_entry("Plate"))
            .with_field(t, length(1.0 + number as f64))
            .into_value()
    }

    /// The value of the member opened at `chain`.
    fn opened(&self, _chain: &CallChain) -> Value {
        length(3.0)
    }
}

fn length(millimetres: f64) -> Value {
    Value::Scalar {
        si_value: millimetres / 1000.0,
        dimension: DimensionVector::LENGTH,
    }
}

/// The core ref of the own member `name`.
fn own(name: &str) -> Ref {
    Ref::binding(INSTANCE).step(member_step(name))
}

/// Steps `unit`'s rounds to their end, answering every read, make and open
/// from `world`, and gives the value and each need's places: its reads,
/// and where each of its makes and opens is read.
fn rounds(case: &str, unit: &Unit, world: &World) -> (Value, Vec<BTreeSet<Ref>>) {
    let mut rounds = Rounds::new(unit, None);
    let mut needs = Vec::new();
    loop {
        match rounds.next() {
            Next::Need(need) => {
                needs.push(
                    need.reads
                        .iter()
                        .cloned()
                        .chain(need.makes.iter().map(Make::value_at))
                        .chain(need.opens.iter().map(Open::value_at))
                        .collect(),
                );
                let reads = need
                    .reads
                    .iter()
                    .map(|at| Answered::Value(world.read(at), None))
                    .collect();
                let children = need
                    .makes
                    .iter()
                    .map(|make| world.made(&make.chain))
                    .chain(need.opens.iter().map(|open| world.opened(&open.chain)))
                    .map(|value| Answered::Value(value, None))
                    .collect();
                rounds.answer(reads, children, Vec::new());
            }
            Next::Finished(end) => return (end.value, needs),
            other => panic!(
                "case `{case}` in {}: the rounds end {other:?}, not finished",
                world.name
            ),
        }
        assert!(
            needs.len() <= MAX_NEEDS,
            "case `{case}` in {}: the rounds take more than {MAX_NEEDS} needs: {needs:?}",
            world.name
        );
    }
}

/// A store that has every answer of `world`, and records the place of each
/// read, make and open asked of it, named as the adapter's reader names it.
struct FullPass<'w> {
    unit: &'w Unit,
    world: &'w World,
    places: RefCell<BTreeSet<Ref>>,
}

impl PendingReader for FullPass<'_> {
    fn read(&self, id: &ValueCellId) -> CellRead {
        let Some(reference) = self.unit.references.get(id) else {
            return CellRead::Here(Value::Undef);
        };
        let at = core_ref(reference)
            .unwrap_or_else(|unbuilt| panic!("{id:?} reads what no kind builds: {unbuilt:?}"));
        let value = self.world.read(&at);
        self.places.borrow_mut().insert(at);
        CellRead::Here(value)
    }

    fn make(&self, request: &MakeRequest) -> CellRead {
        let MadeAt::Chain(chain) = request.at else {
            panic!(
                "`{}` is made through an unnumbered evaluation",
                request.definition
            );
        };
        let make = Make::of_request(chain, request, &HashMap::new());
        self.places.borrow_mut().insert(make.value_at());
        CellRead::Here(self.world.made(chain))
    }

    fn open(&self, request: &OpenRequest) -> CellRead {
        let MadeAt::Chain(chain) = request.at else {
            panic!(
                "`{}` is opened through an unnumbered evaluation",
                request.member
            );
        };
        let open = Open::of_request(chain, request, Class::Other);
        self.places.borrow_mut().insert(open.value_at());
        CellRead::Here(self.world.opened(chain))
    }

    fn function_not_called(&self, function: &str, why: UncalledFunction) -> CellRead {
        panic!("the full pass cannot call `{function}`: {why:?}")
    }

    fn call(&self, request: &CallRequest) -> CellRead {
        panic!("no case of this file calls a built-in given a shape: {request:?}")
    }
}

/// One pass of `unit` given every answer of `world` at once: its value and
/// the places it reads.
fn full_pass(case: &str, unit: &Unit, world: &World) -> (Value, BTreeSet<Ref>) {
    let full = FullPass {
        unit,
        world,
        places: RefCell::default(),
    };
    let values = ValueMap::new();
    let context = EvalContext::new(&values, &unit.functions);
    match eval_expr_or_pending(&unit.tree, &context, &full) {
        Evaluated::Value(value) => (value, full.places.into_inner()),
        Evaluated::Pending => panic!(
            "case `{case}` in {}: a pass given every answer is pending",
            world.name
        ),
    }
}

/// Asserts, in each world, that the places `S.member`'s rounds read are
/// places one pass given every answer reads; then that the harness's full
/// pass is the rounds' last round, and that the case took a round that met a
/// stand-in and a later one. The property is checked first, so a construct
/// that reads more under a stand-in, and so may need fewer rounds, is named
/// by the places it reads.
fn rounds_read_no_place_the_full_pass_does_not(member: &str) {
    let definitions = compiled(SOURCE);
    let unit = member_unit(&definitions, "S", member);
    for world in [World::first(), World::second()] {
        let (rounds_value, needs) = rounds(member, unit, &world);
        let (full_value, full) = full_pass(member, unit, &world);
        let read: BTreeSet<Ref> = needs.iter().flatten().cloned().collect();
        let extra: Vec<&Ref> = read.difference(&full).collect();
        assert!(
            extra.is_empty(),
            "case `{member}` in {world:?}: the rounds read {extra:?}, which one pass given every \
             answer does not read; that pass reads {full:?}, the rounds' needs are {needs:?}"
        );
        let unasked: Vec<&Ref> = full.difference(&read).collect();
        assert!(
            unasked.is_empty(),
            "case `{member}` in {}: the harness's full pass is not the rounds' last round: it \
             reads {unasked:?}, which no round asked",
            world.name
        );
        assert_eq!(
            rounds_value, full_value,
            "case `{member}` in {}: the harness's full pass is not the rounds' last round: the \
             values differ",
            world.name
        );
        assert!(
            needs.len() >= 2,
            "case `{member}` in {world:?} finished in {} need(s): it compares no round that met \
             a stand-in with a later one",
            needs.len()
        );
    }
}

#[test]
fn if_takes_one_arm() {
    rounds_read_no_place_the_full_pass_does_not("if_takes_one_arm")
}

#[test]
fn match_binds_a_variant_payload() {
    rounds_read_no_place_the_full_pass_does_not("match_binds_a_variant_payload")
}

#[test]
fn and_reads_its_decided_right_operand() {
    rounds_read_no_place_the_full_pass_does_not("and_reads_its_decided_right_operand")
}

#[test]
fn or_reads_its_decided_right_operand() {
    rounds_read_no_place_the_full_pass_does_not("or_reads_its_decided_right_operand")
}

#[test]
fn implies_reads_its_decided_right_operand() {
    rounds_read_no_place_the_full_pass_does_not("implies_reads_its_decided_right_operand")
}

#[test]
fn forall_over_a_list() {
    rounds_read_no_place_the_full_pass_does_not("forall_over_a_list")
}

#[test]
fn exists_over_a_pending_collection() {
    rounds_read_no_place_the_full_pass_does_not("exists_over_a_pending_collection")
}

#[test]
fn exists_over_a_set_opens_each_element() {
    rounds_read_no_place_the_full_pass_does_not("exists_over_a_set_opens_each_element")
}

#[test]
fn user_function_with_a_pending_argument() {
    rounds_read_no_place_the_full_pass_does_not("user_function_with_a_pending_argument")
}

#[test]
fn method_call_on_a_pending_receiver() {
    rounds_read_no_place_the_full_pass_does_not("method_call_on_a_pending_receiver")
}

#[test]
fn constructor_call_with_a_pending_argument() {
    rounds_read_no_place_the_full_pass_does_not("constructor_call_with_a_pending_argument")
}

#[test]
fn member_read_opens_a_made_instance() {
    rounds_read_no_place_the_full_pass_does_not("member_read_opens_a_made_instance")
}
