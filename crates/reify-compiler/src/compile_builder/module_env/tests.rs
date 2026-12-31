//! A module's environment built from a compiled module and its tier (PRD
//! cross-module-lexical-scoping C-E1, C-E2). Each assertion names a concrete
//! definition of the fixtures below and the `DefRef` it binds.

use std::collections::{BTreeSet, HashSet};

use reify_core::{DefRef, ModulePath};

use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use reify_core::{DiagnosticCode, Severity, SourceSpan};

use reify_ir::{CompiledFunction, EnumDef};

use super::{ModuleEnv, ModuleEnvs, OwnDefinitions, Unavailable};
use crate::compile_builder::ctx::CompilationCtx;
use crate::compile_builder::enums_phase::bind_resolution_enums;
use crate::compile_builder::functions_phase::ResolutionTable;
use crate::name_env::Origin;
use crate::scope::module_env_view::{
    EmptyModuleEnv, EnvWithTables, ModuleEnvView, ModuleProvider, NoModules,
};
use crate::type_resolution::EnumTable;
use crate::types::{CompiledModule, EntityKind, Foreign, TopologyTemplate};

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

/// A tier module whose occurrence and trait no other module names.
const MORE: &str = "\
occurrence def Op { }
trait Far { }
";

/// A module whose own structure names come from every declaration kind the
/// compile's structure chain reads: a structure, an occurrence and a
/// purpose-nested structure, plus a structure and a trait that share a name
/// with a tier definition.
const NAMES_MAIN: &str = "\
structure def L { }
occurrence def Oc { }
purpose Explore() { structure def InP { } }
structure def S { }
trait Mine { }
trait Tr { }
";

/// (b') `TypeNames` states the rules the module's type resolution binds by,
/// and `names_phase::build_resolution_names` builds the compile's own name
/// sets: the two must not drift. Its structure and trait names equal the
/// compile's `resolution_ctors` structures and `resolution_trait_names`, over
/// the compiled module and over the in-progress definitions alike.
#[test]
fn type_names_match_the_compiles_resolution_names() {
    use crate::compile_builder::ctx::CompilationCtx;
    use crate::compile_builder::resolution_context::resolution_context;
    use crate::prelude_context::PreludeContext;

    let f = Fixture::new();
    let more = compile_at("more", MORE, std::slice::from_ref(&f.std_lo));
    let tier = [&f.parts, &more, &f.std_lo];
    let parsed = reify_syntax::parse(NAMES_MAIN, path("main"));
    assert!(parsed.errors.is_empty(), "fixture: {:?}", parsed.errors);
    let prelude = PreludeContext::new(&tier);
    let resolution = resolution_context(
        CompilationCtx::for_module(parsed.path.clone()),
        &parsed,
        &prelude,
        &ModuleEnvs::of_slice(&tier, None),
    );
    let ctx = &resolution.ctx;
    let compile_structures = names(ctx.resolution_ctors.structure_names());
    let compile_traits = names(&ctx.resolution_trait_names);
    for name in ["L", "Oc", "InP", "S", "X", "Hidden", "Op"] {
        assert!(
            compile_structures.contains(name),
            "NON-VACUITY: the compile's structure names hold {name}: {compile_structures:?}"
        );
    }
    for name in ["Mine", "Tr", "Tr2", "Far"] {
        assert!(
            compile_traits.contains(name),
            "NON-VACUITY: the compile's trait names hold {name}: {compile_traits:?}"
        );
    }

    let compiled = compile_at(
        "main",
        NAMES_MAIN,
        &[f.parts.clone(), more.clone(), f.std_lo.clone()],
    );
    let compiled_env = ModuleEnv::of(OwnDefinitions::compiled(&compiled), &tier);
    let compiled_names = compiled_env.type_names();
    assert_eq!(
        compiled_names.structure_names().collect::<BTreeSet<_>>(),
        compile_structures,
        "TypeNames over the compiled module binds the compile's structure names"
    );
    assert_eq!(
        compiled_names.trait_names().collect::<BTreeSet<_>>(),
        compile_traits,
        "TypeNames over the compiled module binds the compile's trait names"
    );

    let declared: HashSet<&str> = ctx.local_template_name_iter().collect();
    let in_progress = ModuleEnv::of(
        OwnDefinitions::none(&ctx.module).with_template_names(&declared),
        resolution.prelude_refs,
    );
    assert_eq!(
        in_progress
            .type_names()
            .structure_names()
            .collect::<BTreeSet<_>>(),
        compile_structures,
        "TypeNames over the in-progress template names binds the compile's structure names"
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
    assert_eq!(qq.source_module.as_ref(), Some(&f.std_lo.path));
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

    // An in-progress env, the templates compiled so far over the tier,
    // overlays them on the tier's ctor view.
    let in_progress = ModuleEnv::of(
        OwnDefinitions::none(&f.main.path).with_templates(&f.main.templates),
        env.tier(),
    );
    let over = in_progress.ctor_view();
    assert!(std::ptr::eq(over["L"], &f.main.templates[0]));
    assert_eq!(over["S"].module, f.parts.path);
}

// ---- The provider (C-E4) and the Foreign wrapper (C-E6, I4) ----

const DEEP: &str = "\
pub structure def D { }
pub enum Depth { Shallow, Far }
";

const LIB: &str = "\
pub structure def Wrap { sub d = D() }
";

/// A two-hop chain: `lib` is compiled against `[deep, std.lo]`, so its
/// environment needs `deep` as well as `std.lo`.
struct Chain {
    deep: CompiledModule,
    lib: CompiledModule,
    std_lo: CompiledModule,
}

impl Chain {
    fn new() -> Self {
        let std_lo = compile_at("std.lo", STD_LO, &[]);
        let deep = compile_at("deep", DEEP, &[]);
        let lib = compile_at("lib", LIB, &[deep.clone(), std_lo.clone()]);
        assert_eq!(
            lib.compiled_against,
            [deep.path.clone(), std_lo.path.clone()],
            "NON-VACUITY: lib was compiled against deep and std.lo"
        );
        Self { deep, lib, std_lo }
    }
}

/// A std fallback holding `std.lo` alone, as `load_stdlib` would hold the
/// whole stdlib.
fn std_lo_fallback() -> &'static [CompiledModule] {
    static STD: OnceLock<Vec<CompiledModule>> = OnceLock::new();
    STD.get_or_init(|| vec![compile_at("std.lo", STD_LO, &[])])
}

#[test]
fn a_graph_provider_builds_a_two_hop_env_once() {
    let chain = Chain::new();
    let envs = ModuleEnvs::of_graph([&chain.deep, &chain.lib, &chain.std_lo]);

    let lib = envs.env(&chain.lib.path).expect("lib's env is available");
    assert_eq!(lib.module(), &chain.lib.path);
    assert_eq!(
        lib.type_names().structure("D"),
        Some(&DefRef::new(chain.deep.path.clone(), "D")),
        "lib's tier binds deep's definitions"
    );
    assert_eq!(
        lib.type_names().enum_def("Depth"),
        Some(&DefRef::new(chain.deep.path.clone(), "Depth"))
    );
    let again = envs.env(&chain.lib.path).expect("still available");
    assert!(Rc::ptr_eq(&lib, &again), "the env is memoised per path");

    let nowhere = ModulePath::single("nowhere");
    match envs.env(&nowhere) {
        Err(Unavailable { missing, .. }) => assert_eq!(missing, nowhere),
        Ok(_) => panic!("a module the graph does not hold has no env"),
    }
}

#[test]
fn a_slice_provider_is_never_partial() {
    let chain = Chain::new();
    let envs = ModuleEnvs::of_slice(&[&chain.lib], Some(std_lo_fallback));

    match envs.env(&chain.lib.path) {
        Err(unavailable) => assert_eq!(
            unavailable,
            Unavailable {
                needed_by: Some(chain.lib.path.clone()),
                missing: chain.deep.path.clone(),
            },
            "deep is not in the slice, so lib has no env, not a partial one"
        ),
        Ok(_) => panic!("lib's env needs deep"),
    }
    let std_lo = envs
        .env(&chain.std_lo.path)
        .expect("a std module is available through the fallback");
    assert_eq!(std_lo.module(), &chain.std_lo.path);
}

static HIT_CALLS: AtomicUsize = AtomicUsize::new(0);

fn counted_hit_fallback() -> &'static [CompiledModule] {
    HIT_CALLS.fetch_add(1, Ordering::SeqCst);
    std_lo_fallback()
}

static MISS_CALLS: AtomicUsize = AtomicUsize::new(0);

fn counted_miss_fallback() -> &'static [CompiledModule] {
    MISS_CALLS.fetch_add(1, Ordering::SeqCst);
    std_lo_fallback()
}

/// The guard against re-entering `load_stdlib` during the stdlib build: the
/// fallback is consulted only on a std-path miss, and at most once.
#[test]
fn the_std_fallback_is_lazy_and_loaded_once() {
    let chain = Chain::new();
    let hits = ModuleEnvs::of_slice(
        &[&chain.lib, &chain.deep, &chain.std_lo],
        Some(counted_hit_fallback),
    );
    for path in [&chain.lib.path, &chain.deep.path, &chain.std_lo.path] {
        assert!(hits.env(path).is_ok());
    }
    assert_eq!(
        HIT_CALLS.load(Ordering::SeqCst),
        0,
        "every lookup hit the slice"
    );

    let misses = ModuleEnvs::of_slice(&[&chain.deep], Some(counted_miss_fallback));
    assert!(misses.env(&chain.std_lo.path).is_ok());
    assert!(
        misses
            .env(&ModulePath::from_dotted("std.other").unwrap())
            .is_err()
    );
    assert!(misses.env(&ModulePath::single("user_miss")).is_err());
    assert_eq!(
        MISS_CALLS.load(Ordering::SeqCst),
        1,
        "the fallback loads once per provider, and only for a std path"
    );
}

#[test]
fn foreign_text_compiles_in_its_origin_env() {
    let chain = Chain::new();
    let envs = ModuleEnvs::of_graph([&chain.deep, &chain.lib, &chain.std_lo]);
    let consumer = ModulePath::single("consumer");
    let site = SourceSpan::new(3, 9);
    let mut diagnostics = Vec::new();

    let text = Foreign::new(chain.lib.path.clone(), "self.d".to_string());
    assert_eq!(text.syntax(), "self.d");
    assert_eq!(text.origin(), &chain.lib.path);
    let mut calls = 0;
    let compiled = text.compile_with(&envs, &consumer, site, &mut diagnostics, |env, written| {
        calls += 1;
        assert_eq!(
            env.module(),
            &chain.lib.path,
            "the origin's env, not the consumer's"
        );
        assert_eq!(written, "self.d");
        written.len()
    });
    assert_eq!(compiled, Some(6));
    assert_eq!(calls, 1);
    assert!(diagnostics.is_empty(), "got {diagnostics:?}");
}

/// I4: with no env for the origin the text is not compiled at all, so it can
/// never be handed the consumer's tables, and the absence is one Error per
/// (needer, missing) pair.
#[test]
fn foreign_text_with_no_env_is_reported_once_per_pair() {
    let chain = Chain::new();
    let envs = ModuleEnvs::of_slice(&[&chain.lib], None);
    let consumer = ModulePath::single("consumer");
    let nowhere = ModulePath::single("nowhere");
    let site = SourceSpan::new(3, 9);
    let mut diagnostics = Vec::new();

    let absent = Foreign::new(nowhere.clone(), "x".to_string());
    let mut called = false;
    let compiled = absent.compile_with(&envs, &consumer, site, &mut diagnostics, |_, _| {
        called = true;
    });
    assert_eq!(compiled, None);
    assert!(!called, "no env, no compile");
    assert_eq!(diagnostics.len(), 1, "got {diagnostics:?}");
    let error = &diagnostics[0];
    assert_eq!(error.severity, Severity::Error);
    assert_eq!(error.code, Some(DiagnosticCode::ForeignModuleUnavailable));
    assert!(
        error.message.contains("'consumer'") && error.message.contains("'nowhere'"),
        "the Error names both modules: {}",
        error.message
    );
    assert!(
        error.labels.iter().any(|label| label.span == site),
        "labelled at the site: {error:?}"
    );

    // The same pair again: nothing more.
    let _ = absent.compile_with(&envs, &consumer, site, &mut diagnostics, |_, _| ());
    assert_eq!(diagnostics.len(), 1, "once per pair, got {diagnostics:?}");

    // A different pair: a second Error. Here the origin is present, but one of
    // its own tier modules is not, so the origin is what needs it.
    let two_hop = Foreign::new(chain.lib.path.clone(), "self.d".to_string());
    let compiled = two_hop.compile_with(&envs, &consumer, site, &mut diagnostics, |_, _| {
        called = true;
    });
    assert_eq!(compiled, None);
    assert!(!called, "a partial env is never handed out");
    assert_eq!(diagnostics.len(), 2, "got {diagnostics:?}");
    assert!(
        diagnostics[1].message.contains("'lib'") && diagnostics[1].message.contains("'deep'"),
        "{}",
        diagnostics[1].message
    );
}

/// The compile's provider must reach every module of its effective prelude:
/// `compile_module_body` asserts it, at the one place every compile passes
/// through. A provider that misses one of the slice's modules is a
/// programmer error in the entry that built it, and panics naming the
/// invariant.
#[test]
#[should_panic(expected = "ModuleEnvs invariant")]
fn a_provider_missing_a_prelude_module_panics_naming_the_invariant() {
    let f = Fixture::new();
    let parsed = reify_syntax::parse(MAIN, path("main"));
    assert!(parsed.errors.is_empty(), "fixture: {:?}", parsed.errors);
    let envs = ModuleEnvs::of_slice(&[&f.std_lo], None);
    let _ = crate::compile_with_prelude_refs(&parsed, &f.tier(), None, &envs);
}

// ---- The scope's seams (#11488): ModuleEnvView and ModuleProvider ----

const SEAM_PRELUDE: &str = "\
pub structure def Gear { }
";

const SEAM_MAIN: &str = "\
structure def Widget { }
occurrence def Run { }
";

/// A module defining `Widget` (a structure) and `Run` (an occurrence),
/// compiled against a prelude module defining `Gear`.
fn seam_fixture() -> (CompiledModule, CompiledModule) {
    let prelude = compile_at("gears", SEAM_PRELUDE, &[]);
    let main = compile_at("main", SEAM_MAIN, std::slice::from_ref(&prelude));
    (main, prelude)
}

/// Read through the seam, an env reports its own path and binds each name to
/// the template its constructor view binds, of any kind.
#[test]
fn module_env_view_path_and_constructor_agree_with_the_env() {
    let (main, prelude) = seam_fixture();
    let env = ModuleEnv::of(OwnDefinitions::compiled(&main), &[&prelude]);
    let view: &dyn ModuleEnvView = &env;

    assert_eq!(view.path(), env.module());
    assert_eq!(view.path(), &main.path);

    for name in ["Widget", "Gear"] {
        let through_seam = view
            .constructor(name)
            .unwrap_or_else(|| panic!("the seam binds {name}"));
        assert_eq!(
            through_seam.def_ref(),
            env.ctor_view()[name].def_ref(),
            "the seam binds {name} to the env's ctor-view template"
        );
    }
    assert_eq!(
        view.constructor("Gear").unwrap().module,
        prelude.path,
        "NON-VACUITY: Gear comes from the tier"
    );

    let run = view
        .constructor("Run")
        .expect("the seam does not filter by kind");
    assert_eq!(run.entity_kind, EntityKind::Occurrence);
    assert_eq!(run.def_ref(), DefRef::new(main.path.clone(), "Run"));

    assert!(view.constructor("Nope").is_none());
}

/// The constructor view of an env, by name, as the template each name binds.
fn ctor_view_refs(env: &ModuleEnv<'_>) -> std::collections::BTreeMap<String, DefRef> {
    env.ctor_view()
        .iter()
        .map(|(name, template)| (name.clone(), template.def_ref()))
        .collect()
}

/// An env that reuses a tier env's tier constructor view reads that very
/// table and builds none of its own, and binds the constructor view an env
/// over the same definitions and tier builds alone: the in-progress env of an
/// entity or fn body costs one overlay, not a bind of every tier template.
#[test]
fn an_env_reusing_a_tier_envs_ctor_view_binds_as_one_built_alone() {
    let (main, prelude) = seam_fixture();
    let tier = [&prelude];
    let tier_env = ModuleEnv::of(OwnDefinitions::none(&main.path), &tier);
    let own = OwnDefinitions::none(&main.path).with_templates(&main.templates);

    let reusing = ModuleEnv::of(own, tier_env.tier()).reusing_tier_ctor_view(&tier_env);
    let alone = ModuleEnv::of(own, &tier);

    assert!(
        std::ptr::eq(reusing.tier_ctor_view(), tier_env.tier_ctor_view()),
        "the reusing env reads the tier env's own table"
    );
    assert!(
        reusing.tier_ctor_view.get().is_none(),
        "the reusing env builds no tier view of its own"
    );
    assert_eq!(ctor_view_refs(&reusing), ctor_view_refs(&alone));
    assert!(
        ctor_view_refs(&reusing).contains_key("Widget")
            && ctor_view_refs(&reusing).contains_key("Gear"),
        "NON-VACUITY: the view holds an own template and a tier one: {:?}",
        ctor_view_refs(&reusing)
    );
}

/// The empty env binds its path and no constructor, not even one a real
/// module's ctor view binds.
#[test]
fn empty_module_env_binds_no_constructor() {
    let (main, prelude) = seam_fixture();
    let real = ModuleEnv::of(OwnDefinitions::compiled(&main), &[&prelude]);
    assert!(
        real.ctor_view().contains_key("Widget"),
        "NON-VACUITY: a real env binds Widget"
    );

    let p = path("some.module");
    let empty = EmptyModuleEnv::at(&p);
    let view: &dyn ModuleEnvView = &empty;
    assert_eq!(view.path(), &p);
    for name in ["Widget", "Gear", "Run", "Nope"] {
        assert!(
            view.constructor(name).is_none(),
            "the empty env binds no constructor, got one for {name}"
        );
    }
}

/// A provider answers for the modules it holds, std fallback included; the
/// provider of a scope compiled outside a program holds none.
#[test]
fn module_envs_is_a_module_provider() {
    let chain = Chain::new();
    let envs = ModuleEnvs::of_graph([&chain.deep, &chain.lib]);
    let provider: &dyn ModuleProvider = &envs;

    let lib = provider
        .compiled_module(&chain.lib.path)
        .expect("the provider holds lib");
    assert!(std::ptr::eq(lib, &chain.lib));
    let deep = provider
        .compiled_module(&chain.deep.path)
        .expect("the provider holds deep");
    assert!(std::ptr::eq(deep, &chain.deep));
    assert!(provider.compiled_module(&path("absent")).is_none());

    let with_std = ModuleEnvs::of_slice(&[], Some(crate::stdlib_loader::load_stdlib));
    let std_units = path("std.units");
    let through_seam = (&with_std as &dyn ModuleProvider)
        .compiled_module(&std_units)
        .expect("the std fallback answers for std.units");
    assert_eq!(through_seam.path, std_units);
    assert!(std::ptr::eq(
        through_seam,
        with_std
            .module(&std_units)
            .expect("ModuleEnvs::module agrees"),
    ));

    let none: &dyn ModuleProvider = &NoModules;
    for p in [&chain.lib.path, &chain.deep.path, &std_units] {
        assert!(none.compiled_module(p).is_none());
    }
}

// ---- The seam's tables (#11489): enum_table, function_table, EnvWithTables ----

/// Each enum's name, in table order.
fn enum_names(defs: &[EnumDef]) -> Vec<String> {
    defs.iter().map(|e| e.name.clone()).collect()
}

/// The names `table` lets a module spell, in table order.
fn nameable_names(table: &EnumTable<'_>) -> Vec<String> {
    table.nameable().map(|e| e.name.clone()).collect()
}

/// Read through the seam, an env's enum table is the one the module's
/// compile resolves enum names, variants and matches against
/// (`enums_phase::bind_resolution_enums`), hide set included.
#[test]
fn module_env_view_enum_table_is_the_compiles_resolution_enums() {
    let f = Fixture::new();
    let env = f.main_env();
    let view: &dyn ModuleEnvView = &env;
    let table = view.enum_table();

    let mut ctx = CompilationCtx::new();
    ctx.module = f.main.path.clone();
    ctx.enum_defs = f.main.enum_defs.clone();
    bind_resolution_enums(&mut ctx, &f.tier());

    assert_eq!(
        enum_names(table.all_including_hidden()),
        enum_names(ctx.resolution_enums.all_including_hidden()),
        "the seam's table holds the compile's enums, in its order"
    );
    assert_eq!(
        nameable_names(table),
        nameable_names(&ctx.resolution_enums),
        "the seam's table hides what the compile's hides"
    );

    // NON-VACUITY: a hidden enum, an own one and an import shadowing std.
    assert!(enum_names(table.all_including_hidden()).contains(&"Secret".to_owned()));
    assert!(
        !nameable_names(table).contains(&"Secret".to_owned()),
        "parts' non-pub Secret is bound but not nameable"
    );
    assert!(nameable_names(table).contains(&"Own".to_owned()));
    let shade = table
        .nameable()
        .find(|e| e.name == "Shade")
        .expect("Shade is nameable");
    assert_eq!(shade.module, f.parts.path, "parts' Shade shadows std.lo's");
}

/// Moving the enum table out of an env gives the table the env answers,
/// whether the env memoised it first or not.
#[test]
fn into_resolution_enums_moves_out_the_envs_table() {
    let f = Fixture::new();
    let read_first = f.main_env();
    let all = enum_names(read_first.resolution_enums().all_including_hidden());
    let nameable = nameable_names(read_first.resolution_enums());
    assert!(
        all.contains(&"Secret".to_owned()) && !nameable.contains(&"Secret".to_owned()),
        "NON-VACUITY: the table hides parts' non-pub Secret"
    );

    for (env, memoised) in [(read_first, true), (f.main_env(), false)] {
        let table = env.into_resolution_enums();
        assert_eq!(
            enum_names(table.all_including_hidden()),
            all,
            "memoised first: {memoised}"
        );
        assert_eq!(
            nameable_names(&table),
            nameable,
            "memoised first: {memoised}"
        );
    }
}

/// A function's resolution key and the module that defines it.
fn function_keys(
    functions: &[CompiledFunction],
) -> Vec<(String, Vec<reify_core::Type>, ModulePath)> {
    functions
        .iter()
        .map(|function| {
            (
                function.name.clone(),
                function.params.iter().map(|(_, ty)| ty.clone()).collect(),
                function.module.clone(),
            )
        })
        .collect()
}

/// Read through the seam, an env's function table is its own functions, then
/// each tier function that wins its key and shares none with an own one: the
/// compile's call table over the same inputs (`ResolutionTable`).
#[test]
fn module_env_view_function_table_is_own_then_unshadowed_tier_winners() {
    let f = Fixture::new();
    let env = f.main_env();
    let view: &dyn ModuleEnvView = &env;

    let tier = f.tier();
    let tier_env = ModuleEnv::of(OwnDefinitions::none(&f.main.path), &tier);
    let calls = ResolutionTable::new(f.main.functions.clone(), &tier_env);

    let keys = function_keys(view.function_table());
    assert_eq!(keys, function_keys(calls.functions()));

    // NON-VACUITY: main's own g, and exactly one f, parts' (the import
    // shadows std.lo's).
    assert!(
        keys.iter()
            .any(|(name, _, module)| name == "g" && module == &f.main.path),
        "main's g is in the table: {keys:?}"
    );
    let fs: Vec<&ModulePath> = keys
        .iter()
        .filter(|(name, _, _)| name == "f")
        .map(|(_, _, module)| module)
        .collect();
    assert_eq!(fs, vec![&f.parts.path], "one f, parts': {keys:?}");
}

/// The empty env binds no enum and no function, where a real env binds some.
#[test]
fn empty_module_env_binds_no_enum_or_function() {
    let f = Fixture::new();
    let real = f.main_env();
    let real_view: &dyn ModuleEnvView = &real;
    assert!(
        !real_view.enum_table().all_including_hidden().is_empty()
            && !real_view.function_table().is_empty(),
        "NON-VACUITY: a real env binds enums and functions"
    );

    let p = path("some.module");
    let empty = EmptyModuleEnv::at(&p);
    let view: &dyn ModuleEnvView = &empty;
    assert!(view.enum_table().all_including_hidden().is_empty());
    assert!(view.function_table().is_empty());
}

/// An overlay answers the very tables it was given and the inner env's
/// bindings: path, constructor role and member-walk registry.
#[test]
fn env_with_tables_answers_its_tables_and_delegates_bindings() {
    let (main, prelude) = seam_fixture();
    let env = ModuleEnv::of(OwnDefinitions::compiled(&main), &[&prelude]);

    let f = Fixture::new();
    let table = EnumTable::all_nameable_borrowed(&f.main.enum_defs);
    let functions = f.main.functions.clone();
    assert!(
        !table.all_including_hidden().is_empty() && !functions.is_empty(),
        "NON-VACUITY: the overlay's tables are not empty"
    );

    let overlay = EnvWithTables::over(&env, &table, &functions);
    let view: &dyn ModuleEnvView = &overlay;

    assert!(std::ptr::eq(view.enum_table(), &table));
    assert!(std::ptr::eq(view.function_table(), functions.as_slice()));

    assert_eq!(view.path(), &main.path);
    assert_eq!(
        view.constructor("Widget").map(TopologyTemplate::def_ref),
        Some(DefRef::new(main.path.clone(), "Widget")),
    );
    assert_eq!(
        view.constructor("Gear").map(|t| t.module.clone()),
        Some(prelude.path.clone()),
    );
    let registry = view
        .template_registry()
        .expect("the inner env has a member-walk registry");
    assert!(std::ptr::eq(registry, env.ctor_view()));
}
