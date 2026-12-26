//! A module's environment built from a compiled module and its tier (PRD
//! cross-module-lexical-scoping C-E1, C-E2). Each assertion names a concrete
//! definition of the fixtures below and the `DefRef` it binds.

use std::collections::{BTreeSet, HashSet};

use reify_core::{DefRef, ModulePath};

use super::{ModuleEnv, OwnDefinitions};
use crate::name_env::Origin;
use crate::types::{CompiledModule, EntityKind};

fn path(dotted: &str) -> ModulePath {
    ModulePath::from_dotted(dotted).expect("valid dotted path")
}

fn compile_at(dotted: &str, source: &str, prelude: &[CompiledModule]) -> CompiledModule {
    let parsed = reify_syntax::parse(source, path(dotted));
    assert!(
        parsed.errors.is_empty(),
        "fixture {dotted} must parse cleanly, got {:?}",
        parsed.errors
    );
    crate::compile_with_prelude(&parsed, prelude)
}

/// `std.lo` (std tier), `parts` (import tier, compiled against `std.lo`) and
/// `main` (compiled against both). `parts` and `std.lo` both declare `S`,
/// `X`, `Shade` and `f`; `parts`' `X` is an occurrence, `std.lo`'s a
/// structure.
struct Fixture {
    std_lo: CompiledModule,
    parts: CompiledModule,
    main: CompiledModule,
}

const STD_LO: &str = "\
structure def X { }
structure def S { }
enum Shade { Light, Dark }
fn f(x: Real) -> Real { x }
pub unit qq : Length = 0.5
pub constraint def c1 {
    param x : Real
    x > 0
}
trait Tr { }
";

const PARTS: &str = "\
pub structure def S { }
structure def Hidden { }
occurrence def X { }
pub enum Shade { Light, Dark }
enum Secret { A, B }
pub fn f(x: Real) -> Real { x * 2.0 }
pub type Len = Real
pub field def fl : Real -> Real { source = analytical { |x| 100.0 } }
pub trait Tr2 { }
";

const MAIN: &str = "\
structure def L { }
enum Own { P, Q }
fn g() -> Real { 1.0 }
trait Mine { }
";

impl Fixture {
    fn new() -> Self {
        let std_lo = compile_at("std.lo", STD_LO, &[]);
        let parts = compile_at("parts", PARTS, std::slice::from_ref(&std_lo));
        let main = compile_at("main", MAIN, &[parts.clone(), std_lo.clone()]);
        Self {
            std_lo,
            parts,
            main,
        }
    }

    /// `main`'s tier in its compile order: the import before std.
    fn tier(&self) -> [&CompiledModule; 2] {
        [&self.parts, &self.std_lo]
    }

    fn main_env(&self) -> ModuleEnv<'_> {
        ModuleEnv::of(OwnDefinitions::compiled(&self.main), &self.tier())
    }
}

fn names<'a>(keys: impl IntoIterator<Item = &'a String>) -> BTreeSet<&'a str> {
    keys.into_iter().map(String::as_str).collect()
}

/// (a) The enum and function bindings keep their origins; a direct import's
/// non-pub enum is bound but not nameable.
#[test]
fn enum_and_function_bindings_keep_their_origins() {
    let f = Fixture::new();
    let env = f.main_env();
    let enums = env.enums();

    let own = enums
        .bound()
        .winning_candidates()
        .iter()
        .find(|c| c.definition.name == "Own")
        .expect("Own is bound");
    assert_eq!(own.origin, Origin::Local);
    assert!(std::ptr::eq(own.definition, &f.main.enum_defs[0]));

    let shade = enums
        .bound()
        .winning_candidates()
        .iter()
        .find(|c| c.definition.name == "Shade")
        .expect("Shade is bound");
    assert_eq!(shade.origin, Origin::Module(&f.parts.path));
    assert_eq!(shade.definition.module, f.parts.path);

    assert!(
        enums.bound().get("Secret").is_some(),
        "parts' non-pub enum is bound"
    );
    assert!(
        enums.visible().get("Secret").is_none(),
        "parts' non-pub enum is not nameable"
    );
    assert!(enums.hidden().contains("Secret"));
    assert!(!enums.hidden().contains("Shade"));

    let function = |name: &str| {
        env.functions()
            .winning_candidates()
            .iter()
            .find(|c| c.definition.name == name)
            .copied()
            .unwrap_or_else(|| panic!("fn {name} is bound"))
    };
    let f_binding = function("f");
    assert_eq!(f_binding.origin, Origin::Module(&f.parts.path));
    assert_eq!(f_binding.definition.module, f.parts.path);
    assert_eq!(function("g").origin, Origin::Local);
}

/// (b) Type names map to the `DefRef` of the definition they bind (C-I5).
#[test]
fn type_names_map_names_to_def_refs() {
    let f = Fixture::new();
    let env = f.main_env();
    let type_names = env.type_names();
    let main = |name: &str| DefRef::new(f.main.path.clone(), name);
    let parts = |name: &str| DefRef::new(f.parts.path.clone(), name);

    assert_eq!(type_names.enum_def("Own"), Some(&main("Own")));
    assert_eq!(type_names.enum_def("Shade"), Some(&parts("Shade")));
    assert_eq!(type_names.enum_def("Secret"), None, "not nameable");
    assert_eq!(type_names.structure("S"), Some(&parts("S")));
    assert_eq!(type_names.structure("L"), Some(&main("L")));
    assert_eq!(type_names.trait_def("Tr2"), Some(&parts("Tr2")));
    assert_eq!(type_names.trait_def("Mine"), Some(&main("Mine")));
    assert_eq!(type_names.alias("Len"), Some(&parts("Len")));

    // Each value is the winning definition's own stamp.
    let parts_s = f.parts.templates.iter().find(|t| t.name == "S").unwrap();
    assert_eq!(type_names.structure("S"), Some(&parts_s.def_ref()));
    let parts_len = f
        .parts
        .type_aliases
        .iter()
        .find(|a| a.name == "Len")
        .unwrap();
    assert_eq!(type_names.alias("Len"), Some(&parts_len.def_ref()));

    // No template is named `Own` or `Shade`, so both user enums shadow.
    let shadowing: BTreeSet<&str> = names(type_names.shadowing_enums());
    assert_eq!(shadowing, BTreeSet::from(["Own", "Shade"]));
}

/// (b) Where slice order matters: the structure and trait chains are in slice
/// order, while the enum bindings rank the import tier above std whatever the
/// order, as each is bound today.
#[test]
fn type_names_follow_todays_order_rules() {
    let f = Fixture::new();
    let env = ModuleEnv::of(OwnDefinitions::compiled(&f.main), &[&f.std_lo, &f.parts]);
    let type_names = env.type_names();
    assert_eq!(
        type_names.structure("S"),
        Some(&DefRef::new(f.std_lo.path.clone(), "S")),
        "the structure chain takes the tier in slice order"
    );
    assert_eq!(
        type_names.enum_def("Shade"),
        Some(&DefRef::new(f.parts.path.clone(), "Shade")),
        "an import's pub enum outranks std's whatever the slice order"
    );
}

/// (c) The constructor view binds structures only after the name is won, so
/// std's `X` structure loses to parts' occurrence `X`; the sub-target view
/// keeps that occurrence.
#[test]
fn ctor_and_sub_target_views() {
    let f = Fixture::new();
    let env = f.main_env();

    let ctor = env.ctor_view();
    assert!(std::ptr::eq(ctor["L"], &f.main.templates[0]));
    assert_eq!(ctor["S"].module, f.parts.path);
    assert!(
        !ctor.contains_key("X"),
        "parts' occurrence X wins the name, and the ctor view binds structures only"
    );

    let sub_target = env.sub_target_view();
    let x = sub_target.get("X").expect("the sub-target view binds X");
    assert_eq!(x.module, f.parts.path);
    assert_eq!(x.entity_kind, EntityKind::Occurrence);
    assert_eq!(sub_target["L"].module, f.main.path);

    assert!(env.resolves_visible_template("L"));
    assert!(env.resolves_visible_template("S"));
    assert!(!env.resolves_visible_template("Nowhere"));
}

/// (d) Traits, constraint defs, field defs and the trait contracts.
#[test]
fn trait_constraint_and_field_tables() {
    let f = Fixture::new();
    let env = f.main_env();

    assert_eq!(env.traits().get("Mine").unwrap().module, f.main.path);
    assert_eq!(env.traits().get("Tr2").unwrap().module, f.parts.path);
    assert_eq!(env.traits().get("Tr").unwrap().module, f.std_lo.path);

    assert_eq!(
        env.constraint_defs().get("c1").unwrap().module,
        f.std_lo.path
    );
    let field = env.field_defs().get("fl").expect("parts' pub field");
    assert!(std::ptr::eq(field, &f.parts.fields[0]));

    let contracts: BTreeSet<&str> = env.trait_contracts().trait_names().collect();
    assert_eq!(contracts, BTreeSet::from(["Mine", "Tr", "Tr2"]));
}

/// (e) The unit registry resolves a tier module's pub unit.
#[test]
fn unit_registry_resolves_a_tier_unit() {
    let f = Fixture::new();
    let env = f.main_env();
    let qq = env.units().lookup("qq").expect("std.lo's qq");
    assert_eq!(qq.factor, 0.5);
    assert_eq!(
        qq.source_module.as_deref(),
        Some(f.std_lo.path.to_string().as_str())
    );
}

/// (f) Two envs over one module bind the same definitions, and building one
/// leaves no state behind for another compile.
#[test]
fn an_env_is_a_pure_function_of_its_inputs() {
    let f = Fixture::new();
    let unrelated = "structure def U { param s : Shade }\n";
    let before = compile_at("unrelated", unrelated, &[]);
    assert!(
        !before.diagnostics.is_empty(),
        "NON-VACUITY: the unrelated compile cannot name Shade on its own"
    );

    let first = f.main_env();
    let second = f.main_env();
    for name in ["Own", "Shade", "Secret"] {
        assert!(std::ptr::eq(
            first.enums().bound().get(name).unwrap(),
            second.enums().bound().get(name).unwrap()
        ));
    }
    assert!(std::ptr::eq(
        first.ctor_view()["S"],
        second.ctor_view()["S"]
    ));
    let _ = (
        first.type_names(),
        first.functions(),
        first.traits(),
        first.units(),
        first.trait_contracts(),
        first.sub_target_view(),
    );

    let after = compile_at("unrelated", unrelated, &[]);
    assert_eq!(
        format!("{:?}", after.diagnostics),
        format!("{:?}", before.diagnostics),
        "building an env changed an unrelated compile"
    );
}

/// (g) An env over no own definitions binds only the tier.
#[test]
fn a_tier_env_binds_only_the_tier() {
    let f = Fixture::new();
    let env = ModuleEnv::of(OwnDefinitions::none(&f.main.path), &f.tier());

    assert!(env.enums().bound().get("Own").is_none());
    assert_eq!(
        env.enums().bound().get("Shade").unwrap().module,
        f.parts.path
    );
    let functions: HashSet<&str> = env
        .functions()
        .winners()
        .map(|function| function.name.as_str())
        .collect();
    assert!(functions.contains("f") && !functions.contains("g"));
    assert!(env.ctor_view().contains_key("S"));
    assert!(!env.ctor_view().contains_key("L"));
    assert_eq!(env.type_names().structure("L"), None);
    assert_eq!(
        env.type_names().structure("S"),
        Some(&DefRef::new(f.parts.path.clone(), "S"))
    );

    // A growing local slice overlays the tier's ctor view.
    let over = env.ctor_view_over(&f.main.templates);
    assert!(std::ptr::eq(over["L"], &f.main.templates[0]));
    assert_eq!(over["S"].module, f.parts.path);
}
