//! The leaf refusal policy at the public seam (docs/prds/v0_6/syntax-lowering-contract.md
//! §6.2, D3, D4): a faulty LEAF is lowered first, so a precise inner diagnostic survives, and
//! is then refused, so its AST never disagrees with its source. Only when the inner pass was
//! silent does the leaf speak for itself, as `invalid <label>: <bounded excerpt>` located at
//! its first fault. A CONTAINER (structure, trait, guarded block, …) is never refused whole:
//! its faulty members are.
//!
//! INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md). Sources are
//! inlined, a fixture is named by its stem only, and every offset is derived from the source.

use reify_ast::{Declaration, FieldSource, MemberDecl, ParseError, ParsedModule};
use reify_core::ModulePath;

fn parse(source: &str) -> ParsedModule {
    reify_syntax::parse(source, ModulePath::single("leaf_refusal_test"))
}

/// The module's only error, which must start with `prefix`; a failure names every error.
#[track_caller]
fn sole_error_starting_with<'m>(module: &'m ParsedModule, prefix: &str) -> &'m ParseError {
    let errors = &module.errors;
    assert_eq!(
        errors.len(),
        1,
        "expected exactly one error, got: {errors:?}"
    );
    let error = &errors[0];
    assert!(
        error.message.starts_with(prefix),
        "expected an error starting with {prefix:?}, got: {errors:?}"
    );
    error
}

/// The byte offset of `needle` in `source`, plus `delta`.
#[track_caller]
fn offset_of(source: &str, needle: &str, delta: usize) -> usize {
    source
        .find(needle)
        .unwrap_or_else(|| panic!("{needle:?} not in {source:?}"))
        + delta
}

#[track_caller]
fn assert_starts_at(error: &ParseError, offset: usize) {
    assert_eq!(
        error.span.start as usize, offset,
        "expected the diagnostic to start at byte {offset}, got: {error:?}"
    );
}

#[track_caller]
fn structure<'m>(module: &'m ParsedModule, name: &str) -> &'m reify_ast::StructureDef {
    module
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Structure(s) if s.name == name => Some(s),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no structure {name} in {:?}", module.declarations))
}

fn member_names(members: &[MemberDecl]) -> Vec<String> {
    members
        .iter()
        .map(|m| match m {
            MemberDecl::Param(p) => format!("param {}", p.name),
            MemberDecl::Let(l) => format!("let {}", l.name),
            MemberDecl::Sub(s) => format!("sub {}", s.name),
            MemberDecl::Fn(f) => format!("fn {}", f.name),
            MemberDecl::GuardedGroup(_) => "guarded group".to_string(),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn slc_annotation_arg_fault_is_refused_at_the_missing_operand() {
    let source = "@foo(1 +)\nstructure S { param a : Real = 1 }\n";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid annotation: ");
    assert_eq!(error.message, "invalid annotation: @foo(1 +)");
    let missing_operand = offset_of(source, "+)", 1);
    assert_starts_at(error, missing_operand);
    assert_eq!(
        error.span.end as usize, missing_operand,
        "zero-width: {error:?}"
    );
    assert!(structure(&module, "S").annotations.is_empty());
}

#[test]
fn top_level_annotation_with_an_empty_argument_is_refused() {
    let source = "@foo(1,, 2)\nstructure S { param x: Real }";
    let module = parse(source);
    // The ERROR sits in an argument, so expression lowering names it and the leaf stays silent.
    let error = sole_error_starting_with(&module, "unexpected 'ERROR' in expression: ");
    assert_eq!(error.message, "unexpected 'ERROR' in expression: ,");
    assert_starts_at(error, offset_of(source, ",,", 0));
    assert!(structure(&module, "S").annotations.is_empty());
}

#[test]
fn top_level_pragma_with_an_empty_argument_is_refused() {
    let source = "#version(0.1,,)\nimport a.b";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid pragma: ");
    assert_eq!(error.message, "invalid pragma: #version(0.1,,)");
    assert_starts_at(error, offset_of(source, ",,", 0));
    assert!(module.pragmas.is_empty(), "{:?}", module.pragmas);
    assert!(
        module
            .declarations
            .iter()
            .any(|d| matches!(d, Declaration::Import(i) if i.path == "a.b")),
        "{:?}",
        module.declarations
    );
}

/// A refused `#cfg` no longer gates the import it precedes: the import is kept unconditional,
/// and the error itself gates compilation.
#[test]
fn faulty_cfg_pragma_is_refused_and_gates_no_import() {
    let source = "#cfg(0.1,,)\nimport a.b";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid pragma: ");
    assert_eq!(error.message, "invalid pragma: #cfg(0.1,,)");
    assert_starts_at(error, offset_of(source, ",,", 0));
    let import = module
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Import(i) => Some(i),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no import in {:?}", module.declarations));
    assert!(
        import.cfg_predicates.is_empty(),
        "{:?}",
        import.cfg_predicates
    );
}

#[test]
fn structure_body_annotation_fault_is_refused_and_the_member_kept() {
    let source = "structure S {\n  @foo(1 +)\n  param x: Real = 1\n}\n";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid annotation: ");
    assert_eq!(error.message, "invalid annotation: @foo(1 +)");
    assert_starts_at(error, offset_of(source, "+)", 1));
    match structure(&module, "S").members.as_slice() {
        [MemberDecl::Param(x)] => {
            assert_eq!(x.name, "x");
            assert!(x.annotations.is_empty(), "{:?}", x.annotations);
        }
        other => panic!("expected only param x, got {:?}", member_names(other)),
    }
}

#[test]
fn structure_body_pragma_fault_is_refused_and_the_member_kept() {
    let source = "structure S {\n  #frob(0.1,,)\n  param x: Real = 1\n}\n";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid pragma: ");
    assert_eq!(error.message, "invalid pragma: #frob(0.1,,)");
    assert_starts_at(error, offset_of(source, ",,", 0));
    let s = structure(&module, "S");
    assert!(s.pragmas.is_empty(), "{:?}", s.pragmas);
    assert_eq!(member_names(&s.members), ["param x"]);
}

#[test]
fn trait_body_annotation_fault_is_refused_and_the_fn_kept() {
    let source = "trait T {\n  @foo(1 +)\n  fn f(self) -> Real\n}\n";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid annotation: ");
    assert_eq!(error.message, "invalid annotation: @foo(1 +)");
    assert_starts_at(error, offset_of(source, "+)", 1));
    let t = module
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Trait(t) => Some(t),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no trait in {:?}", module.declarations));
    match t.members.as_slice() {
        [MemberDecl::Fn(f)] => {
            assert_eq!(f.name, "f");
            assert!(f.annotations.is_empty(), "{:?}", f.annotations);
        }
        other => panic!("expected only fn f, got {:?}", member_names(other)),
    }
}

#[test]
fn faulty_enum_is_refused_whole() {
    let source = "enum E { A { f: } B }";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid enum declaration: ");
    assert_starts_at(error, offset_of(source, "{ f:", 0));
    assert!(
        !module
            .declarations
            .iter()
            .any(|d| matches!(d, Declaration::Enum(_))),
        "{:?}",
        module.declarations
    );
}

fn has_field(module: &ParsedModule) -> bool {
    module
        .declarations
        .iter()
        .any(|d| matches!(d, Declaration::Field(_)))
}

#[test]
fn slc_field_analytical_fault_is_refused_at_the_missing_operand() {
    let source = "field def F : Length -> Real { source = analytical { 1 + } }\n";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid analytical field source: ");
    assert_eq!(
        error.message,
        "invalid analytical field source: analytical { 1 + }"
    );
    assert_starts_at(error, offset_of(source, "+ }", 1));
    assert!(!has_field(&module), "{:?}", module.declarations);
}

#[test]
fn composed_field_source_fault_is_refused_at_the_missing_operand() {
    let source = "field def F : Length -> Real { source = composed { 1 + } }";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid composed field source: ");
    assert_eq!(
        error.message,
        "invalid composed field source: composed { 1 + }"
    );
    assert_starts_at(error, offset_of(source, "+ }", 1));
    assert!(!has_field(&module), "{:?}", module.declarations);
}

/// A faulty config entry is refused where it breaks, so the compiler is never handed an
/// imported source that seems to lack a key the author wrote (fk-653f242d7f93).
#[test]
fn slc_field_imported_fault_is_refused_at_the_faulty_entry() {
    let source =
        "field def F : Length -> Real { source = imported { path = \"a.vdb\" format = } }\n";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid field config entry: ");
    assert_eq!(error.message, "invalid field config entry: format =");
    assert_starts_at(error, offset_of(source, "format =", "format =".len()));
    assert!(!has_field(&module), "{:?}", module.declarations);
}

#[test]
fn sampled_field_config_fault_is_refused_at_the_faulty_entry() {
    let source = "field def F : Length -> Real { source = sampled { a = 1 b = } }";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid field config entry: ");
    assert_eq!(error.message, "invalid field config entry: b =");
    assert_starts_at(error, offset_of(source, "b =", "b =".len()));
    assert!(!has_field(&module), "{:?}", module.declarations);
}

#[test]
fn an_error_in_a_field_config_block_is_reported_by_the_block() {
    let source = "field def F : Length -> Real { source = imported { path = \"a.vdb\" ) } }";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "syntax error in imported field source");
    assert_starts_at(error, offset_of(source, ")", 0));
    assert!(!has_field(&module), "{:?}", module.declarations);
}

#[test]
fn a_well_formed_imported_field_still_lowers() {
    let source = "field def F : Length -> Real { source = imported { path = \"a.vdb\" format = OpenVDB grid = \"density\" } }";
    let module = parse(source);
    assert!(module.errors.is_empty(), "{:?}", module.errors);
    let field_source = module
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Field(f) => Some(&f.source),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no field in {:?}", module.declarations));
    match field_source {
        FieldSource::Imported { path, format, grid } => {
            assert_eq!(path.as_deref(), Some("a.vdb"));
            assert_eq!(format.as_deref(), Some("OpenVDB"));
            assert_eq!(grid.as_deref(), Some("density"));
        }
        other => panic!("expected an imported source, got {other:?}"),
    }
}

/// A guarded block is a container: it is lowered rather than refused whole, so its own ERROR
/// arm reports the junk and its well-formed members survive.
#[test]
fn guarded_block_is_lowered_as_a_container() {
    let source = "structure S {\n  param x: Real = 1\n  where x > 0 {\n    let a = 1\n    ) (\n      ] [\n    let b = 2\n  }\n}\n";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "syntax error in guarded block");
    assert_eq!(error.message, "syntax error in guarded block");
    assert_starts_at(error, offset_of(source, ") ", 0));
    let group = structure(&module, "S")
        .members
        .iter()
        .find_map(|m| match m {
            MemberDecl::GuardedGroup(g) => Some(g),
            _ => None,
        })
        .expect("S keeps its guarded group");
    assert_eq!(member_names(&group.members), ["let a", "let b"]);
}

/// A sub is a leaf: its faulty specialization body refuses the whole sub, while the body's
/// own member diagnostic (run first) locates the fault.
#[test]
fn faulty_sub_is_refused_whole_and_its_body_member_located() {
    let source = "structure M { param p: Real = 1 }\nstructure S { sub motor : M { let y = } }";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid let: ");
    assert_eq!(error.message, "invalid let: let y =");
    assert_starts_at(error, offset_of(source, "let y =", "let y =".len()));
    let s = structure(&module, "S");
    assert!(
        !s.members
            .iter()
            .any(|m| matches!(m, MemberDecl::Sub(sub) if sub.name == "motor")),
        "{:?}",
        member_names(&s.members)
    );
}

#[test]
fn faulty_member_let_is_refused_and_its_structure_kept() {
    let source = "structure S {\n  param x: Real = 1\n  let y =\n}\n";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid let: ");
    assert_eq!(error.message, "invalid let: let y =");
    assert_starts_at(error, offset_of(source, "let y =", "let y =".len()));
    assert_eq!(member_names(&structure(&module, "S").members), ["param x"]);
}

#[test]
fn function_body_faults_keep_their_inner_message() {
    let missing_value = "fn f(x: Int) -> Int { let y = ; x }";
    let module = parse(missing_value);
    let error = sole_error_starting_with(&module, "invalid let binding in function body");
    assert_eq!(error.message, "invalid let binding in function body");
    assert_starts_at(error, offset_of(missing_value, "let y =", "let y =".len()));

    let t9 = "structure T {\n  fn f(i: Int) -> Real {\n    let x0 = 1\n    x0 * 2\n  }\n}\n";
    let t9_module = parse(t9);
    assert!(
        t9_module.errors.iter().any(|e| e
            .message
            .contains("missing ';' after `let` binding in function body")),
        "{:?}",
        t9_module.errors
    );

    for module in [&module, &t9_module] {
        assert!(
            !module
                .errors
                .iter()
                .any(|e| e.message.starts_with("invalid function definition")),
            "{:?}",
            module.errors
        );
    }
}

/// A faulty match discriminant is refused by the match leaf at its first fault, not by an
/// inner "unable to lower" report spanning the discriminant from its start.
#[test]
fn faulty_match_discriminant_is_refused_at_the_missing_operand() {
    let source = "structure S { match x + { A => sub h : H } }";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid match arm decl block: ");
    assert_eq!(
        error.message,
        "invalid match arm decl block: match x + { A => sub h : H }"
    );
    let missing_operand = offset_of(source, "x +", "x +".len());
    assert_starts_at(error, missing_operand);
    assert_eq!(
        error.span.end as usize, missing_operand,
        "zero-width: {error:?}"
    );
    assert!(structure(&module, "S").members.is_empty());
}

/// A chain cut short by a fault is refused by the chain leaf at the fault, not by the
/// element-count rule spanning the whole chain.
#[test]
fn faulty_chain_is_refused_at_the_missing_element() {
    let source = "structure S { chain a -> }";
    let module = parse(source);
    let error = sole_error_starting_with(&module, "invalid chain: ");
    assert_eq!(error.message, "invalid chain: chain a ->");
    let missing_element = offset_of(source, "a ->", "a ->".len());
    assert_starts_at(error, missing_element);
    assert_eq!(
        error.span.end as usize, missing_element,
        "zero-width: {error:?}"
    );
    assert!(structure(&module, "S").members.is_empty());
}

#[track_caller]
fn only_declaration(module: &ParsedModule) -> &Declaration {
    match module.declarations.as_slice() {
        [declaration] => declaration,
        other => panic!("expected one declaration, got {other:?}"),
    }
}

/// The module's only error is exactly `message`, starting at `offset`.
#[track_caller]
fn assert_sole_refusal(module: &ParsedModule, message: &str, offset: usize) {
    let error = sole_error_starting_with(module, message);
    assert_eq!(error.message, message);
    assert_starts_at(error, offset);
}

#[test]
fn faulty_associated_type_is_refused_and_its_structure_kept() {
    let source = "structure S {\n  type X = List<1 +>\n  param a: Real = 1\n}\n";
    let module = parse(source);
    assert_sole_refusal(
        &module,
        "invalid associated type: type X = List<1 +>",
        offset_of(source, "+>", 0),
    );
    assert_eq!(member_names(&structure(&module, "S").members), ["param a"]);
}

#[test]
fn faulty_function_signature_is_refused_and_its_trait_kept() {
    let source = "trait T {\n  fn g(self, x: ) -> Real\n  fn f(self) -> Real\n}\n";
    let module = parse(source);
    assert_sole_refusal(
        &module,
        "invalid function signature: fn g(self, x: ) -> Real",
        offset_of(source, "x:", "x:".len()),
    );
    let Declaration::Trait(t) = only_declaration(&module) else {
        panic!("expected trait T, got {:?}", module.declarations);
    };
    assert_eq!(member_names(&t.members), ["fn f"]);
}

#[test]
fn trait_body_pragma_fault_is_refused_and_the_fn_kept() {
    let source = "trait T {\n  #frob(0.1,,)\n  fn f(self) -> Real\n}\n";
    let module = parse(source);
    assert_sole_refusal(
        &module,
        "invalid pragma: #frob(0.1,,)",
        offset_of(source, ",,", 0),
    );
    let Declaration::Trait(t) = only_declaration(&module) else {
        panic!("expected trait T, got {:?}", module.declarations);
    };
    assert!(t.pragmas.is_empty(), "{:?}", t.pragmas);
    assert_eq!(member_names(&t.members), ["fn f"]);
}

#[test]
fn purpose_body_default_fault_is_refused_and_the_member_kept() {
    let source = "purpose P(s: S) {\n  default Length = (1 +)\n  let a = 1\n}\n";
    let module = parse(source);
    assert_sole_refusal(
        &module,
        "invalid default declaration: default Length = (1 +)",
        offset_of(source, "1 +", "1 +".len()),
    );
    let Declaration::Purpose(p) = only_declaration(&module) else {
        panic!("expected purpose P, got {:?}", module.declarations);
    };
    assert!(p.defaults.is_empty(), "{:?}", p.defaults);
    assert_eq!(member_names(&p.members), ["let a"]);
}

#[test]
fn purpose_body_pragma_fault_is_refused_and_the_member_kept() {
    let source = "purpose P(s: S) {\n  #frob(0.1,,)\n  let a = 1\n}\n";
    let module = parse(source);
    assert_sole_refusal(
        &module,
        "invalid pragma: #frob(0.1,,)",
        offset_of(source, ",,", 0),
    );
    let Declaration::Purpose(p) = only_declaration(&module) else {
        panic!("expected purpose P, got {:?}", module.declarations);
    };
    assert!(p.pragmas.is_empty(), "{:?}", p.pragmas);
    assert_eq!(member_names(&p.members), ["let a"]);
}

#[test]
fn constraint_def_pragma_fault_is_refused_and_the_def_kept() {
    let source = "constraint def Eq {\n  #frob(0.1,,)\n  param x: Length\n  x > 0\n}\n";
    let module = parse(source);
    assert_sole_refusal(
        &module,
        "invalid pragma: #frob(0.1,,)",
        offset_of(source, ",,", 0),
    );
    let Declaration::Constraint(c) = only_declaration(&module) else {
        panic!("expected constraint def Eq, got {:?}", module.declarations);
    };
    assert!(c.pragmas.is_empty(), "{:?}", c.pragmas);
    let params: Vec<&str> = c.params.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(params, ["x"]);
    assert_eq!(c.predicates.len(), 1, "{:?}", c.predicates);
}

#[test]
fn guarded_block_annotation_fault_is_refused_and_the_member_kept() {
    let source = "structure S {\n  param x: Real = 1\n  where x > 0 {\n    @foo(1 +)\n    let a = 1\n  }\n}\n";
    let module = parse(source);
    assert_sole_refusal(
        &module,
        "invalid annotation: @foo(1 +)",
        offset_of(source, "+)", 1),
    );
    let group = structure(&module, "S")
        .members
        .iter()
        .find_map(|m| match m {
            MemberDecl::GuardedGroup(g) => Some(g),
            _ => None,
        })
        .expect("S keeps its guarded group");
    match group.members.as_slice() {
        [MemberDecl::Let(a)] => {
            assert_eq!(a.name, "a");
            assert!(a.annotations.is_empty(), "{:?}", a.annotations);
        }
        other => panic!("expected only let a, got {:?}", member_names(other)),
    }
}
