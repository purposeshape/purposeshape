//! Specialisations of generic definitions in the definition list
//! (docs/prds/instances-on-the-core.md section 5.2): the specialisation a
//! sub's type arguments name, with each type parameter substituted in its
//! member table; how a type argument is spelled for the scope that reads it;
//! and what a specialisation's lowering reports, each once.

use std::path::Path;

use reify_core::{DefinitionName, DiagnosticCode, PathStep, Severity, Type};
use reify_eval_source::{
    DeclaredType, Definition, Marks, Member, MemberTable, SourceOutput, default_roots,
};

use super::names;
use crate::common::{accepted, entry_definition, name};
use crate::modules::module_definition;

/// The entry module's generic `generic` specialised by `arguments`.
fn spec(generic: &str, arguments: Vec<DefinitionName>) -> DefinitionName {
    entry_definition(generic).with_type_arguments(arguments)
}

fn listed<'o>(output: &'o SourceOutput, definition: &DefinitionName) -> &'o Definition {
    output
        .definitions
        .get(definition)
        .unwrap_or_else(|| panic!("{definition:?} is listed: {:?}", names(&output.definitions)))
}

fn member_named<'t>(table: &'t MemberTable, member: &str) -> &'t Member {
    table
        .iter()
        .find(|written| written.name == Some(name(member)))
        .unwrap_or_else(|| panic!("`{member}` is in the table: {table:#?}"))
}

fn braces_of<'t>(table: &'t MemberTable, sub: &str) -> &'t MemberTable {
    member_named(table, sub)
        .braces
        .as_ref()
        .unwrap_or_else(|| panic!("the sub `{sub}` has braces"))
}

fn structure(written: &str) -> DeclaredType {
    DeclaredType::Value(Type::StructureRef(written.to_string()))
}

fn assert_no_error(output: &SourceOutput) {
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "no Error diagnostic: {errors:#?}");
}

const HOLDER_OF_A_SEAL: &str = "
trait Seal {}
structure def GasketSeal : Seal { param thickness : Real = 2.0 }
structure def Box { param k : Int = 0 }
structure def Holder<S: Seal> {
    param seal : S
    param n : Int = 1
    let same = seal
    sub inner : Box { let kept : S = seal }
}
structure def Top {
    sub h = Holder<GasketSeal>()
    sub g : Holder<GasketSeal>
    let through = h.seal
}
";

#[test]
fn a_written_type_argument_names_one_specialisation_with_its_types_substituted() {
    let output = accepted(Path::new("holder.ri"), HOLDER_OF_A_SEAL);
    let holder_gasket = spec("Holder", vec![entry_definition("GasketSeal")]);
    let top = listed(&output, &entry_definition("Top"));
    for sub in ["h", "g"] {
        assert_eq!(
            member_named(&top.members, sub).declared_type,
            DeclaredType::Definition(holder_gasket.clone()),
            "`Top.{sub}` names the specialisation"
        );
    }

    let listed_names = names(&output.definitions);
    let at: Vec<usize> = listed_names
        .iter()
        .enumerate()
        .filter(|(_, listed)| **listed == holder_gasket)
        .map(|(position, _)| position)
        .collect();
    assert_eq!(
        at.len(),
        1,
        "one entry per specialisation: {listed_names:?}"
    );
    let last_declared = listed_names
        .iter()
        .rposition(|listed| listed.module().is_none() && listed.type_arguments().is_empty())
        .expect("the entry file declares definitions");
    assert!(
        at[0] > last_declared,
        "the specialisation follows the entry file's definitions: {listed_names:?}"
    );

    let specialised = listed(&output, &holder_gasket);
    for cell in ["seal", "same"] {
        assert_eq!(
            member_named(&specialised.members, cell).declared_type,
            structure("GasketSeal"),
            "`{cell}` is typed by the type argument"
        );
    }
    let n = member_named(&specialised.members, "n");
    assert_eq!(n.declared_type, DeclaredType::Value(Type::Int));
    assert!(n.unit.is_some(), "`n`'s default is a unit");
    assert_eq!(
        member_named(braces_of(&specialised.members, "inner"), "kept").declared_type,
        structure("GasketSeal"),
        "a braces `let` written with the type parameter is typed by the type argument"
    );
    assert_eq!(
        specialised.marks,
        Marks {
            test: false,
            needs_type_arguments: false,
            public: false,
        }
    );

    let generic = listed(&output, &entry_definition("Holder"));
    let type_param = DeclaredType::Value(Type::TypeParam("S".to_string()));
    assert_eq!(
        member_named(&generic.members, "seal").declared_type,
        type_param
    );
    assert_eq!(
        member_named(braces_of(&generic.members, "inner"), "kept").declared_type,
        type_param
    );

    assert_eq!(
        member_named(&top.members, "through").declared_type,
        structure("GasketSeal"),
        "the owner reads through the sub with the specialisation's types"
    );
    assert!(top.uses.contains(&holder_gasket), "{:?}", top.uses);
    assert!(
        top.uses.contains(&entry_definition("Holder")),
        "{:?}",
        top.uses
    );
    assert_eq!(
        default_roots(&output.definitions),
        vec![entry_definition("Top")]
    );
    assert_no_error(&output);
}

#[test]
fn type_arguments_reach_through_an_outer_type_parameter_and_a_default() {
    let source = "
trait Seal {}
structure def GasketSeal : Seal { param thickness : Real = 2.0 }
structure def Holder<S: Seal> { param seal : S }
structure def Outer<U: Seal> { sub h : Holder<U> }
structure def Defaulted<S: Seal = GasketSeal> { param seal : S }
structure def Top {
    sub o : Outer<GasketSeal> { let s = h.seal }
    sub d : Defaulted
}
";
    let output = accepted(Path::new("outer.ri"), source);
    let gasket = || entry_definition("GasketSeal");
    let outer_gasket = spec("Outer", vec![gasket()]);
    let holder_gasket = spec("Holder", vec![gasket()]);
    let top = listed(&output, &entry_definition("Top"));
    assert_eq!(
        member_named(&top.members, "o").declared_type,
        DeclaredType::Definition(outer_gasket.clone())
    );
    assert_eq!(
        member_named(&listed(&output, &outer_gasket).members, "h").declared_type,
        DeclaredType::Definition(holder_gasket.clone()),
        "the outer argument reaches the inner sub's type argument"
    );
    listed(&output, &holder_gasket);
    assert_eq!(
        member_named(&listed(&output, &entry_definition("Outer")).members, "h").declared_type,
        DeclaredType::Definition(entry_definition("Holder")),
        "the generic's own entry names the inner generic as is"
    );
    assert_eq!(
        member_named(braces_of(&top.members, "o"), "s").declared_type,
        structure("GasketSeal"),
        "a braces read through the target's own sub is typed through its specialisation"
    );

    let defaulted = spec("Defaulted", vec![gasket()]);
    assert_eq!(
        member_named(&top.members, "d").declared_type,
        DeclaredType::Definition(defaulted.clone()),
        "a missing argument is the parameter's default"
    );
    assert_eq!(
        member_named(&listed(&output, &defaulted).members, "seal").declared_type,
        structure("GasketSeal")
    );
    assert_no_error(&output);
}

/// The defect's reproducing test: the existing compile's monomorph of a
/// resolved `auto` panicked the second output.
#[test]
fn a_resolved_auto_type_argument_names_the_compilers_choice() {
    let single = "
trait Seal {}
structure def GraphiteSeal : Seal { param t : Length = 2mm }
structure def Bearing<T: Seal> { param n : Int = 1 }
structure def Assembly {
    sub b = Bearing<auto: Seal>()
    let m = b.n
}
";
    let free = "
trait Seal {}
structure def GraphiteSeal : Seal { param t : Length = 2mm }
structure def ORingSeal : Seal { param t : Length = 3mm }
structure def Bearing<T: Seal> { param n : Int = 1 }
structure def Loose { sub b = Bearing<auto(free): Seal>() }
";
    let bearing_graphite = spec("Bearing", vec![entry_definition("GraphiteSeal")]);
    for (source, owner) in [(single, "Assembly"), (free, "Loose")] {
        let output = accepted(Path::new("chosen.ri"), source);
        let table = &listed(&output, &entry_definition(owner)).members;
        assert_eq!(
            member_named(table, "b").declared_type,
            DeclaredType::Definition(bearing_graphite.clone()),
            "`{owner}.b` names the compiler's choice"
        );
        listed(&output, &bearing_graphite);
        if owner == "Assembly" {
            assert_eq!(
                member_named(table, "m").declared_type,
                DeclaredType::Value(Type::Int)
            );
        }
        assert_no_error(&output);
    }
}

#[test]
fn a_generics_recursion_with_no_guard_is_reported_once() {
    let source = "
trait Seal {}
structure def GasketSeal : Seal { param thickness : Real = 2.0 }
structure def L<T: Seal> { sub n : L<T> }
structure def Top { sub l : L<GasketSeal> }
";
    let output = accepted(Path::new("recursing.ri"), source);
    listed(&output, &spec("L", vec![entry_definition("GasketSeal")]));
    let recursions: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::RecursiveSubWithoutGuard))
        .collect();
    assert_eq!(
        recursions.len(),
        1,
        "one written sub, one report: {recursions:#?}"
    );
    assert!(
        recursions[0].message.contains("`n`"),
        "{}",
        recursions[0].message
    );
}

#[test]
fn a_specialisation_is_never_a_default_root() {
    let source = "
trait Seal {}
structure def A : Seal {}
structure def H<S: Seal> { param n : Int = 1 }
structure def G<T: Seal> { sub x : H<A> }
";
    let output = accepted(Path::new("never_root.ri"), source);
    listed(&output, &spec("H", vec![entry_definition("A")]));
    assert_eq!(
        default_roots(&output.definitions),
        vec![entry_definition("A")],
        "rule D's fallback makes a root only of a definition the entry file declares"
    );
}

#[test]
fn a_value_read_from_a_specialised_sub_is_a_value_of_the_specialisation() {
    let source = "
trait Seal {}
structure def GasketSeal : Seal { param thickness : Real = 2.0 }
structure def Holder<S: Seal> {
    param seal : S
    param n : Int = 1
    let secret = 3
}
structure def Outer<U: Seal> { sub held : Holder<U> }
structure def Top {
    sub h : Holder<GasketSeal>
    let whole = h
    let peek = whole.n
    let hidden = whole.secret
}
structure def Wrapper { sub o : Outer<GasketSeal> { let w = held } }
";
    let output = accepted(Path::new("value_of_specialisation.ri"), source);
    let holder_gasket = spec("Holder", vec![entry_definition("GasketSeal")]);
    let top = listed(&output, &entry_definition("Top"));

    let peek = member_named(&top.members, "peek")
        .unit
        .expect("`peek` has a unit");
    let references: Vec<_> = top.units.get(peek).references.iter().collect();
    assert_eq!(references.len(), 1, "{references:#?}");
    assert_eq!(
        references[0].steps,
        vec![PathStep::Member(name("whole"))],
        "`whole` is a value; its `n` is a member read the unit's tree keeps"
    );

    let private_reads: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(private_reads.len(), 1, "{private_reads:#?}");
    assert_eq!(
        private_reads[0].code,
        Some(DiagnosticCode::PrivateLetReadFromAnotherDefinition)
    );
    assert!(
        private_reads[0].message.contains("`hidden`"),
        "{}",
        private_reads[0].message
    );

    let wrapper = listed(&output, &entry_definition("Wrapper"));
    assert!(
        wrapper.uses.contains(&holder_gasket),
        "the braces `let w` is a value of `Outer<GasketSeal>`'s own sub: {:?}",
        wrapper.uses
    );
}

/// The diagnostics of `output` with the code `code`.
fn coded(output: &SourceOutput, code: DiagnosticCode) -> Vec<&reify_core::Diagnostic> {
    output
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(code))
        .collect()
}

/// The text of `source` that `diagnostic`'s first label marks.
fn marked<'s>(source: &'s str, diagnostic: &reify_core::Diagnostic) -> &'s str {
    let span = diagnostic
        .labels
        .first()
        .unwrap_or_else(|| panic!("the diagnostic marks a site: {diagnostic:#?}"))
        .span;
    &source[span.start as usize..span.end as usize]
}

#[test]
fn a_generics_body_error_is_reported_once_however_often_it_is_specialised() {
    let source = "
trait Seal {}
structure def GasketSeal : Seal { param thickness : Real = 2.0 }
structure def ORingSeal : Seal { param thickness : Real = 1.0 }
structure def Plate { let area = 1 }
structure def Holder<S: Seal> {
    param seal : S
    let bad = nope + 1
    sub p : Plate
    let peek = p.area
}
structure def Top {
    sub a : Holder<GasketSeal>
    sub b : Holder<ORingSeal>
}
";
    let output = accepted(Path::new("specialised_twice.ri"), source);
    for seal in ["GasketSeal", "ORingSeal"] {
        listed(&output, &spec("Holder", vec![entry_definition(seal)]));
    }

    let unresolved = coded(&output, DiagnosticCode::UnresolvedName);
    let private_reads = coded(&output, DiagnosticCode::PrivateLetReadFromAnotherDefinition);
    for diagnostic in &unresolved {
        assert_eq!(marked(source, diagnostic), "nope");
    }
    for diagnostic in &private_reads {
        assert!(
            marked(source, diagnostic).contains("p.area"),
            "{diagnostic:#?}"
        );
        assert!(
            diagnostic.message.contains("`peek`"),
            "{}",
            diagnostic.message
        );
    }
    assert_eq!(
        unresolved.len(),
        1,
        "the lowering finds `nope` at one site: {unresolved:#?}"
    );
    assert_eq!(
        private_reads.len(),
        1,
        "typing `peek`'s references finds `p.area` at one site: {private_reads:#?}"
    );
}

#[test]
fn a_recursion_only_a_specialisation_closes_is_reported() {
    let source = "
trait Seal {}
structure def C : Seal {}
structure def A { sub b : B<C> }
structure def B<T: Seal> { sub x : A }
";
    let output = accepted(Path::new("closed_by_a_specialisation.ri"), source);
    let recursions = coded(&output, DiagnosticCode::RecursiveSubWithoutGuard);
    assert_eq!(recursions.len(), 2, "{recursions:#?}");
    for sub in ["`b`", "`x`"] {
        assert!(
            recursions.iter().any(|d| d.message.contains(sub)),
            "the cycle A -> B<C> -> A reports {sub}: {recursions:#?}"
        );
    }
}

#[test]
fn a_recursion_through_a_generic_argument_over_an_own_parameter_is_reported() {
    let source = "
trait Seal {}
structure def GasketSeal : Seal { param thickness : Real = 2.0 }
structure def Wrap<T: Seal> : Seal { param n : Int = 1 }
structure def L<T: Seal> { sub n : L<Wrap<T>> }
structure def Top { sub l : L<GasketSeal> }
";
    let output = accepted(Path::new("recursing_through_wrap.ri"), source);
    let recursions = coded(&output, DiagnosticCode::RecursiveSubWithoutGuard);
    assert_eq!(recursions.len(), 1, "{recursions:#?}");
    assert!(
        recursions[0].message.contains("`n`"),
        "{}",
        recursions[0].message
    );
}

#[test]
fn a_recursion_through_a_specialisations_unresolved_sub_is_reported() {
    let source = "
trait Seal {}
structure def C : Seal {}
structure def Wrap<T: Seal> : Seal { param n : Int = 1 }
structure def A { sub b : B<C> }
structure def B<T: Seal> { sub x : H<Wrap<T>> }
structure def H<U: Seal> { sub y : A }
";
    let output = accepted(Path::new("closed_through_an_unresolved_sub.ri"), source);
    let recursions = coded(&output, DiagnosticCode::RecursiveSubWithoutGuard);
    assert_eq!(recursions.len(), 3, "{recursions:#?}");
    for sub in ["`b`", "`x`", "`y`"] {
        assert!(
            recursions.iter().any(|d| d.message.contains(sub)),
            "the cycle A -> B<C> -> H -> A reports {sub}: {recursions:#?}"
        );
    }
}

/// The program whose entry file `main.ri` writes `main` and whose every
/// `(module, text)` of `modules` is written to `<module>.ri` beside it,
/// compiled through `main.ri`. The entry file's definitions have no module,
/// whatever its `module` line says.
fn modules_beside_main(modules: &[(&str, &str)], main: &str) -> SourceOutput {
    let dir = tempfile::tempdir().expect("a temporary directory");
    for (module, text) in modules {
        std::fs::write(dir.path().join(format!("{module}.ri")), text)
            .unwrap_or_else(|e| panic!("{module}.ri written: {e}"));
    }
    std::fs::write(dir.path().join("main.ri"), main).expect("main.ri written");
    accepted(&dir.path().join("main.ri"), main)
}

/// The program whose entry file `main.ri` writes `main` and whose module
/// `lib.ri` writes `lib`, compiled through `main.ri`.
fn two_modules(lib: &str, main: &str) -> SourceOutput {
    modules_beside_main(&[("lib", lib)], main)
}

/// The steps of the one reference the unit of `definition`'s member
/// `member` holds.
fn steps_of_only_reference(definition: &Definition, member: &str) -> Vec<PathStep> {
    let unit = member_named(&definition.members, member)
        .unit
        .unwrap_or_else(|| panic!("`{member}` has a unit"));
    let references: Vec<_> = definition.units.get(unit).references.iter().collect();
    assert_eq!(
        references.len(),
        1,
        "`{member}`'s unit holds one reference: {references:#?}"
    );
    references[0].steps.clone()
}

/// The steps of a reference to the value `seal` through the members
/// `through`. Its `thickness` is a member read the unit's tree keeps, not a
/// step (κ₃, #10652).
fn through_to_seal(through: &[&str]) -> Vec<PathStep> {
    through
        .iter()
        .chain(&["seal"])
        .map(|member| PathStep::Member(name(member)))
        .collect()
}

/// The declared type of the entry file's `MySeal`'s `thickness`.
fn thickness_type(output: &SourceOutput) -> &DeclaredType {
    &member_named(
        &listed(output, &entry_definition("MySeal")).members,
        "thickness",
    )
    .declared_type
}

/// The library's `Holder` specialised by the entry file's `MySeal`.
fn lib_holder_of_user_seal() -> DefinitionName {
    module_definition("lib", "Holder").with_type_arguments(vec![entry_definition("MySeal")])
}

const MAIN_TOP_READS_THROUGH_A_LIB_HOLDER: &str = "module main
import lib
structure def MySeal : Seal { param thickness : Real = 2.0 }
structure def Top {
    sub h : Holder<MySeal>
    let deep = h.seal.thickness
}
";

#[test]
fn a_library_generic_reads_the_users_argument_not_a_private_namesake() {
    let lib = "module lib
pub trait Seal {}
structure def MySeal : Seal { let thickness = 1 }
pub structure def Holder<S: Seal> { param seal : S }
";
    let output = two_modules(lib, MAIN_TOP_READS_THROUGH_A_LIB_HOLDER);
    let user = entry_definition("MySeal");
    let libs = module_definition("lib", "MySeal");
    let holder = lib_holder_of_user_seal();
    let top = listed(&output, &entry_definition("Top"));
    assert_eq!(
        member_named(&top.members, "h").declared_type,
        DeclaredType::Definition(holder.clone())
    );
    let uses = &listed(&output, &holder).uses;
    assert!(
        uses.contains(&user) && !uses.contains(&libs),
        "the argument is the user's `MySeal`, not lib's private one: {uses:?}"
    );

    assert!(
        coded(&output, DiagnosticCode::PrivateLetReadFromAnotherDefinition).is_empty(),
        "`deep` reads the user's `param`, not lib's private `let`"
    );
    assert_no_error(&output);
    assert_eq!(
        steps_of_only_reference(top, "deep"),
        through_to_seal(&["h"])
    );
    assert_eq!(
        &member_named(&top.members, "deep").declared_type,
        thickness_type(&output)
    );
}

#[test]
fn a_library_generic_specialised_by_a_user_type_reads_it_as_a_value() {
    let lib = "module lib
pub trait Seal {}
pub structure def Holder<S: Seal> { param seal : S }
";
    let main = format!(
        "{MAIN_TOP_READS_THROUGH_A_LIB_HOLDER}\
         structure def Wrapper {{ sub g : Holder<MySeal> {{ let w = seal.thickness }} }}\n"
    );
    let output = two_modules(lib, &main);
    let holder = lib_holder_of_user_seal();
    let top = listed(&output, &entry_definition("Top"));
    assert_eq!(
        steps_of_only_reference(top, "deep"),
        through_to_seal(&["h"]),
        "`deep` reads the value `seal`"
    );
    let uses = &listed(&output, &holder).uses;
    assert!(uses.contains(&entry_definition("MySeal")), "{uses:?}");

    let thickness = thickness_type(&output);
    assert_eq!(&member_named(&top.members, "deep").declared_type, thickness);
    let wrapper = listed(&output, &entry_definition("Wrapper"));
    assert_eq!(
        &member_named(braces_of(&wrapper.members, "g"), "w").declared_type,
        thickness,
        "a braces scope over the specialisation types the argument too"
    );
    assert_no_error(&output);
}

#[test]
fn a_name_a_library_generic_writes_stays_its_modules() {
    let lib = "module lib
pub trait Seal {}
structure def MySeal : Seal { param thickness : Real = 1.0 }
pub structure def Holder<S: Seal> {
    param seal : S
    param other : MySeal
}
";
    let main = "module main
import lib
structure def MySeal : Seal { param thickness : Real = 2.0 }
structure def Top { sub h : Holder<MySeal> }
";
    let output = two_modules(lib, main);
    let user = entry_definition("MySeal");
    let libs = module_definition("lib", "MySeal");
    let uses = &listed(&output, &lib_holder_of_user_seal()).uses;
    assert!(
        uses.contains(&libs) && uses.contains(&user),
        "`other` names lib's `MySeal` and `seal` the user's: {uses:?}"
    );
    let generic_uses = &listed(&output, &module_definition("lib", "Holder")).uses;
    assert!(
        generic_uses.contains(&libs) && !generic_uses.contains(&user),
        "the generic's own entry names only what its text writes: {generic_uses:?}"
    );
    assert_no_error(&output);
}

#[test]
fn a_library_generics_body_reads_its_argument_from_the_users_module() {
    let lib = "module lib
pub trait Seal { param thickness : Real }
pub structure def Holder<S: Seal> {
    param seal : S
    let t = seal.thickness
}
";
    let main = "module main
import lib
structure def MySeal : Seal { param thickness : Real = 2.0 }
structure def Top { sub h = Holder<MySeal>(seal: MySeal()) }
";
    let output = two_modules(lib, main);
    let holder = listed(&output, &lib_holder_of_user_seal());
    assert_eq!(
        steps_of_only_reference(holder, "t"),
        through_to_seal(&[]),
        "the specialisation's own unit reads the value `seal`"
    );
    assert_eq!(
        &member_named(&holder.members, "t").declared_type,
        thickness_type(&output)
    );
    assert!(
        holder.uses.contains(&entry_definition("MySeal")),
        "{:?}",
        holder.uses
    );
    assert_no_error(&output);
}

/// Reproduces declared defect review:10660:119a39ca8631 (ruling
/// esc-10660-15): a type argument spelled only by its registered name failed
/// every overload typed by the argument's written name.
#[test]
fn a_type_argument_is_spelled_plainly_where_the_scope_binds_its_name() {
    let source = "
trait Seal {}
structure def GasketSeal : Seal { param thickness : Real = 2.0 }
fn kind_of(s: GasketSeal) -> Int { 1 }
structure def Holder<S: Seal> {
    param seal : S
    let k = kind_of(seal)
}
structure def Top {
    sub h : Holder<GasketSeal>
    let k = kind_of(h.seal)
}
";
    let output = accepted(Path::new("spelled_plainly.ri"), source);
    let int = DeclaredType::Value(Type::Int);
    assert_eq!(
        member_named(&listed(&output, &entry_definition("Top")).members, "k").declared_type,
        int,
        "the owner's call takes the value read through the sub as a `GasketSeal`"
    );
    let holder_gasket = spec("Holder", vec![entry_definition("GasketSeal")]);
    assert_eq!(
        member_named(&listed(&output, &holder_gasket).members, "k").declared_type,
        int,
        "the specialisation's own call takes its `seal` as a `GasketSeal`"
    );
    let unmatched = coded(&output, DiagnosticCode::NoMatchingOverload);
    assert!(unmatched.is_empty(), "{unmatched:#?}");
    assert_no_error(&output);
}

/// Reproduces declared defect review:10660:222e470f672d (ruling
/// esc-10660-15): with the argument spelled by its registered name, a
/// trait-typed overload won at the trait-object wildcard, with no diagnostic.
#[test]
fn an_overload_typed_by_the_argument_is_chosen_over_a_trait_typed_one() {
    let source = "
trait Seal {}
structure def GasketSeal : Seal { param thickness : Real = 2.0 }
fn kind_of(s: GasketSeal) -> Int { 1 }
fn kind_of(s: Seal) -> Bool { true }
structure def Holder<S: Seal> { param seal : S }
structure def Top {
    sub h : Holder<GasketSeal>
    let k = kind_of(h.seal)
}
";
    let output = accepted(Path::new("overload_by_argument.ri"), source);
    assert_eq!(
        member_named(&listed(&output, &entry_definition("Top")).members, "k").declared_type,
        DeclaredType::Value(Type::Int),
        "the overload typed by `GasketSeal` is chosen, not the one typed by `Seal`"
    );
    assert_no_error(&output);
}

/// The invariant of ruling esc-10660-15: no scope gains a binding under a
/// written name, so a library generic's call keeps naming its own function.
#[test]
fn a_name_a_library_generic_calls_stays_its_own_function() {
    let lib = "module lib
pub trait Seal {}
fn Gasket() -> Real { 1.0 }
pub structure def Holder<S: Seal> {
    param seal : S
    let g = Gasket()
}
";
    let main = "module main
import lib
structure def Gasket : Seal { param thickness : Real = 2.0 }
structure def Top { sub h : Holder<Gasket> }
";
    let output = two_modules(lib, main);
    let specialised = listed(
        &output,
        &module_definition("lib", "Holder").with_type_arguments(vec![entry_definition("Gasket")]),
    );
    let generic = listed(&output, &module_definition("lib", "Holder"));
    let g = &member_named(&specialised.members, "g").declared_type;
    assert_eq!(
        g,
        &member_named(&generic.members, "g").declared_type,
        "the specialisation's `g` calls lib's `Gasket` as the generic's own entry does"
    );
    assert!(
        !matches!(g, DeclaredType::Value(Type::StructureRef(_))),
        "`Gasket()` is lib's function, not a construction of the user's structure: {g:?}"
    );
    assert_no_error(&output);
}

/// Skeptic point 2 of ruling esc-10660-15: an import's private namesake is
/// in the module's constructor view but not in its sub targets, so the
/// argument read through the specialisation stays the public definition.
#[test]
fn a_read_through_a_type_argument_reads_its_definition_not_an_imports_private_namesake() {
    let a = "module a
structure def MySeal { let thickness = 1 }
";
    let b = "module b
pub trait Seal {}
pub structure def MySeal : Seal { param thickness : Real = 2.0 }
";
    let main = "module main
import a
import b
structure def Holder<S: Seal> { param seal : S }
structure def Top {
    sub h : Holder<MySeal>
    let deep = h.seal.thickness
}
";
    let output = modules_beside_main(&[("a", a), ("b", b)], main);
    let bs = module_definition("b", "MySeal");
    let holder = entry_definition("Holder").with_type_arguments(vec![bs.clone()]);
    let top = listed(&output, &entry_definition("Top"));
    assert_eq!(
        member_named(&top.members, "h").declared_type,
        DeclaredType::Definition(holder.clone())
    );
    assert!(
        coded(&output, DiagnosticCode::PrivateLetReadFromAnotherDefinition).is_empty(),
        "`deep` reads b's `param`, not a's private `let`"
    );
    assert_no_error(&output);
    assert_eq!(
        &member_named(&top.members, "deep").declared_type,
        &member_named(&listed(&output, &bs).members, "thickness").declared_type
    );
    let uses = &listed(&output, &holder).uses;
    assert!(
        uses.contains(&bs) && !uses.contains(&module_definition("a", "MySeal")),
        "the argument is b's `MySeal`, not a's private one: {uses:?}"
    );
}
