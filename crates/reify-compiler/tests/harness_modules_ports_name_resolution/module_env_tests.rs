//! The module environment's inputs and identity (PRD
//! cross-module-lexical-scoping ζ, task 11487): every definition records the
//! module it was compiled in (C-I4), and its `DefRef` comes from that stamp
//! (C-I5). Each compiled module records the modules its compile could see
//! (C-E3).

use std::fs;
use std::time::Instant;

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::{
    compile_program, compile_program_with_parsed_entry, entry_dir_resolver,
};
use reify_compiler::{CompiledModule, ModuleEnvs, compile, compile_with_prelude, stdlib_loader};
use reify_core::{DefRef, DiagnosticCode, ModulePath, Severity};
use reify_ir::Satisfaction;
use reify_test_support::mocks::MockConstraintChecker;

/// One definition of every stamped kind: an enum, a structure def, an
/// occurrence, a structure nested in a purpose, a trait, a type alias, a
/// constraint def and a unit. Bodies need no prelude.
const EVERY_KIND: &str = r#"
enum Hue { Red, Green }

structure def Plate { let v = 0 }

occurrence def Hole { let v = 1 }

purpose Check(subject : Structure) {
    structure def Inner { let v = 2 }
}

trait Marked {}

type Ratio = Real

constraint def Positive {
    param x : Real
    x > 0
}

unit meter : Length
"#;

fn compile_at(path: &ModulePath) -> CompiledModule {
    let parsed = reify_syntax::parse(EVERY_KIND, path.clone());
    assert!(
        parsed.errors.is_empty(),
        "fixture must parse cleanly, got {:?}",
        parsed.errors
    );
    compile_with_prelude(&parsed, &[])
}

/// Every definition of `module` names `path` as its module.
fn assert_every_definition_is_stamped(module: &CompiledModule, path: &ModulePath) {
    let names = |v: Vec<&str>| v.join(", ");
    assert_eq!(
        module
            .enum_defs
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["Hue"],
        "NON-VACUITY: the fixture's enum compiled"
    );
    let mut templates: Vec<&str> = module.templates.iter().map(|t| t.name.as_str()).collect();
    templates.sort_unstable();
    assert_eq!(
        templates,
        ["Hole", "Inner", "Plate"],
        "NON-VACUITY: the structure def, the occurrence and the purpose-nested structure compiled"
    );
    assert!(
        !module.trait_defs.is_empty()
            && !module.type_aliases.is_empty()
            && !module.constraint_defs.is_empty()
            && !module.units.is_empty(),
        "NON-VACUITY: traits {}, aliases {}, constraint defs {}, units {}",
        names(module.trait_defs.iter().map(|d| d.name.as_str()).collect()),
        names(
            module
                .type_aliases
                .iter()
                .map(|d| d.name.as_str())
                .collect()
        ),
        names(
            module
                .constraint_defs
                .iter()
                .map(|d| d.name.as_str())
                .collect()
        ),
        names(module.units.iter().map(|d| d.name.as_str()).collect()),
    );

    for e in &module.enum_defs {
        assert_eq!(&e.module, path, "enum {}", e.name);
    }
    for t in &module.templates {
        assert_eq!(&t.module, path, "template {}", t.name);
    }
    for t in &module.trait_defs {
        assert_eq!(&t.module, path, "trait {}", t.name);
    }
    for a in &module.type_aliases {
        assert_eq!(&a.module, path, "type alias {}", a.name);
    }
    for c in &module.constraint_defs {
        assert_eq!(&c.module, path, "constraint def {}", c.name);
    }
    for u in &module.units {
        assert_eq!(&u.module, path, "unit {}", u.name);
    }
}

#[test]
fn every_definition_records_the_module_it_was_compiled_in() {
    let lib_parts = ModulePath::from_dotted("lib.parts").expect("valid dotted path");
    let module = compile_at(&lib_parts);
    assert_every_definition_is_stamped(&module, &lib_parts);

    // A second path, so the stamp is the compile's path and not a constant.
    let single = ModulePath::single("solo");
    let solo = compile_at(&single);
    assert_every_definition_is_stamped(&solo, &single);

    // C-I5: the DefRef of each kind is built from its stamp.
    let def = |name: &str| DefRef::new(lib_parts.clone(), name);
    let enum_def = module
        .enum_defs
        .iter()
        .find(|e| e.name == "Hue")
        .expect("Hue");
    assert_eq!(enum_def.def_ref(), def("Hue"));
    let plate = module
        .templates
        .iter()
        .find(|t| t.name == "Plate")
        .expect("Plate");
    assert_eq!(plate.def_ref(), def("Plate"));
    let inner = module
        .templates
        .iter()
        .find(|t| t.name == "Inner")
        .expect("Inner");
    assert_eq!(inner.def_ref(), def("Inner"));
    let marked = module
        .trait_defs
        .iter()
        .find(|t| t.name == "Marked")
        .expect("Marked");
    assert_eq!(marked.def_ref(), def("Marked"));
    let ratio = module
        .type_aliases
        .iter()
        .find(|a| a.name == "Ratio")
        .expect("Ratio");
    assert_eq!(ratio.def_ref(), def("Ratio"));
    let positive = module
        .constraint_defs
        .iter()
        .find(|c| c.name == "Positive")
        .expect("Positive");
    assert_eq!(positive.def_ref(), def("Positive"));
    let meter = module
        .units
        .iter()
        .find(|u| u.name == "meter")
        .expect("meter");
    assert_eq!(meter.def_ref(), def("meter"));
}

/// A definition of an embedded std module carries its std path. No std module
/// declares both a unit and an enum, so the unit is read from `std.units` and
/// the enum from `std.fields`.
#[test]
fn a_std_definition_records_its_std_module() {
    let stdlib = stdlib_loader::load_stdlib();
    let module_at = |dotted: &str| -> &CompiledModule {
        let path = ModulePath::from_dotted(dotted).expect("valid dotted path");
        stdlib
            .iter()
            .find(|m| m.path == path)
            .unwrap_or_else(|| panic!("the stdlib has a module {dotted}"))
    };

    let units = module_at("std.units");
    let m = units
        .units
        .iter()
        .find(|u| u.name == "m")
        .expect("std.units declares `m`");
    assert_eq!(m.module, units.path);
    assert_eq!(m.def_ref(), DefRef::new(units.path.clone(), "m"));

    let fields = module_at("std.fields");
    let method = fields
        .enum_defs
        .iter()
        .find(|e| e.name == "InterpolationMethod")
        .expect("std.fields declares InterpolationMethod");
    assert_eq!(method.module, fields.path);
    assert_eq!(
        method.def_ref(),
        DefRef::new(fields.path.clone(), "InterpolationMethod")
    );
}

fn path(dotted: &str) -> ModulePath {
    ModulePath::from_dotted(dotted).expect("valid dotted path")
}

/// C-E3 through a program compile: each module records the modules its
/// compile could see, in precedence order, after cfg filtering and the
/// re-export closure.
#[test]
fn a_program_module_records_what_its_compile_could_see() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let main_source = "module main\nimport lib\nimport std.units\n\
                       #cfg(target = \"wasm\")\nimport gated\n\
                       structure def Rig { sub b = Box() }\n";
    let files = [
        (
            "lib.ri",
            "module lib\nimport deep\npub import shapes\npub structure def Box { }\n",
        ),
        ("deep.ri", "module deep\npub structure def Hidden { }\n"),
        ("shapes.ri", "module shapes\npub structure def Disc { }\n"),
        ("gated.ri", "module gated\npub structure def Gate { }\n"),
    ];
    for (name, source) in files {
        fs::write(dir.join(name), source).unwrap();
    }
    let entry = dir.join("main.ri");
    fs::write(&entry, main_source).unwrap();
    let cfg = CfgSet::host_default();
    assert_ne!(
        cfg.target.as_deref(),
        Some("wasm"),
        "NON-VACUITY: the host cfg must not satisfy the gated import"
    );
    let program = compile_program(
        &entry,
        main_source,
        &entry_dir_resolver(&entry),
        &cfg,
        &MockConstraintChecker::new().with_default(Satisfaction::Indeterminate),
    );

    // The entry: its import tier, read back from `program.imports` so the
    // test does not restate the closure rule.
    let tier: Vec<ModulePath> = program
        .imports
        .iter()
        .map(|unit| unit.module.path.clone())
        .collect();
    for expected in ["lib", "shapes", "std.units"] {
        assert!(
            tier.contains(&path(expected)),
            "NON-VACUITY: the entry's tier holds {expected}, got {tier:?}"
        );
    }
    assert_eq!(program.entry().compiled_against, tier);
    assert!(
        !program.entry().compiled_against.contains(&path("gated")),
        "a cfg-gated-out import is not among what the entry could see"
    );

    // A user import: its private import, then its re-export, in
    // visible_imports order. A leaf sees nothing.
    let lib = program.modules.get(&path("lib")).expect("lib compiled");
    assert_eq!(lib.compiled_against, [path("deep"), path("shapes")]);
    let deep = program.modules.get(&path("deep")).expect("deep compiled");
    assert!(
        deep.compiled_against.is_empty(),
        "a leaf compiled against nothing, got {:?}",
        deep.compiled_against
    );
}

/// C-E3 through the slice entries: the slice handed in, or nothing under
/// `#no_prelude` and for `compile`.
#[test]
fn a_slice_compile_records_its_slice() {
    let parse = |source: &str, at: &str| {
        let parsed = reify_syntax::parse(source, path(at));
        assert!(
            parsed.errors.is_empty(),
            "fixture must parse cleanly, got {:?}",
            parsed.errors
        );
        parsed
    };
    let a = compile(&parse("pub structure def A { }\n", "lib.a"));
    let b = compile(&parse("pub structure def B { }\n", "lib.b"));
    assert!(
        a.compiled_against.is_empty(),
        "`compile` compiles against nothing, got {:?}",
        a.compiled_against
    );

    let user = parse("structure def U { }\n", "user");
    let against = compile_with_prelude(&user, &[a.clone(), b.clone()]);
    assert_eq!(against.compiled_against, [a.path.clone(), b.path.clone()]);

    let bare = parse("#no_prelude\n\nstructure def U { }\n", "bare");
    let no_prelude = compile_with_prelude(&bare, &[a, b]);
    assert!(
        no_prelude.compiled_against.is_empty(),
        "a `#no_prelude` module could see nothing, got {:?}",
        no_prelude.compiled_against
    );
}

/// Write each `(relative path, source)` under `dir`, creating directories.
fn write_tree(dir: &std::path::Path, files: &[(&str, &str)]) {
    for (name, source) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, source).unwrap();
    }
}

fn checker() -> MockConstraintChecker {
    MockConstraintChecker::new().with_default(Satisfaction::Indeterminate)
}

/// The entry's diagnostics with `code`.
fn with_code(
    program: &reify_compiler::program::CompiledProgram,
    code: DiagnosticCode,
) -> Vec<&reify_core::Diagnostic> {
    program
        .entry()
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(code))
        .collect()
}

/// Q8: a dirty buffer `dir/foo.ri` that is not on disk, whose import `bar`
/// imports `foo`, makes the import DAG resolve `foo` to `dir/foo/mod.ri`,
/// so two files claim the path `foo`. That is an Error naming the path and
/// both files, labelled at the buffer's `module` declaration. The program
/// provider binds the path to the entry, the buffer being edited.
#[test]
fn a_buffer_and_a_file_claiming_one_path_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    write_tree(
        dir,
        &[
            ("foo/mod.ri", "module foo\npub fn f() -> Real { 1.0 }\n"),
            (
                "bar.ri",
                "module bar\nimport foo\npub fn g() -> Real { f() }\n",
            ),
        ],
    );
    let entry = dir.join("foo.ri");
    let buffer = "module foo\nimport bar\nstructure def S { let x = g() }\n";
    let program = compile_program(
        &entry,
        buffer,
        &entry_dir_resolver(&entry),
        &CfgSet::host_default(),
        &checker(),
    );

    let other = dir.join("foo").join("mod.ri");
    assert_eq!(program.entry().path, path("foo"));
    assert!(
        program
            .sources
            .iter()
            .any(|s| s.module_key == "foo" && s.path == other),
        "NON-VACUITY: the DAG compiled `foo` from foo/mod.ri beside the entry, got {:?}",
        program.sources
    );

    let claimed = with_code(&program, DiagnosticCode::ModulePathClaimedTwice);
    assert_eq!(claimed.len(), 1, "got {:?}", program.entry().diagnostics);
    let error = claimed[0];
    assert_eq!(error.severity, Severity::Error);
    for needle in [
        "'foo'".to_string(),
        entry.display().to_string(),
        other.display().to_string(),
    ] {
        assert!(
            error.message.contains(&needle),
            "the Error names {needle}: {}",
            error.message
        );
    }

    let label = error.labels.first().expect("the Error is labelled");
    let labelled = &buffer[label.span.start as usize..label.span.end as usize];
    assert!(
        labelled.starts_with("module foo"),
        "the label is on the entry's module declaration, got {labelled:?}"
    );
    assert!(
        label.message.contains(&other.display().to_string()),
        "the label names the other file: {}",
        label.message
    );

    let held = program
        .modules
        .get(&path("foo"))
        .expect("NON-VACUITY: the program also holds the DAG's `foo`");
    assert!(!std::ptr::eq(held, program.entry()));
    let envs = ModuleEnvs::of_program(&program, Some(stdlib_loader::load_stdlib));
    let bound = envs.module(&path("foo")).expect("the provider holds `foo`");
    assert!(
        std::ptr::eq(bound, program.entry()),
        "the provider binds `foo` to the entry, not to foo/mod.ri"
    );
    let env = envs.env(&path("foo")).expect("`foo` has an env");
    assert_eq!(
        env.type_names().structure("S"),
        Some(&DefRef::new(path("foo"), "S")),
        "`foo`'s env is built from the buffer, which declares S"
    );
}

/// An entry on disk that its own import chain reaches back to is a circular
/// import, not two files claiming one path: the DAG fails `foo` and holds no
/// second `foo`.
#[test]
fn an_entry_on_disk_reached_back_through_its_import_is_a_cycle() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let buffer = "module foo\nimport bar\nstructure def S { let x = g() }\n";
    write_tree(
        dir,
        &[
            ("foo.ri", buffer),
            (
                "bar.ri",
                "module bar\nimport foo\npub fn g() -> Real { 1.0 }\n",
            ),
        ],
    );
    let entry = dir.join("foo.ri");
    let program = compile_program(
        &entry,
        buffer,
        &entry_dir_resolver(&entry),
        &CfgSet::host_default(),
        &checker(),
    );
    assert!(
        program
            .entry()
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error
                && d.message.contains("circular dependency detected")),
        "the import back to the entry is a cycle: {:?}",
        program.entry().diagnostics
    );
    assert!(
        with_code(&program, DiagnosticCode::ModulePathClaimedTwice).is_empty(),
        "got {:?}",
        program.entry().diagnostics
    );
}

/// Two paths that canonicalise to one file are one file. The saved `foo.ri`
/// has no import, the buffer adds `import bar`, and `bar` imports `foo`, so
/// the DAG compiles `foo` from the saved file. The entry is named through a
/// symlinked directory and the resolver roots at the real one, so the two
/// paths differ as written: no Error.
#[cfg(unix)]
#[test]
fn an_entry_path_that_canonicalises_to_the_dags_file_is_not_a_claim() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("real");
    write_tree(
        &real,
        &[
            ("foo.ri", "module foo\nstructure def Saved { }\n"),
            (
                "bar.ri",
                "module bar\nimport foo\npub fn g() -> Real { 1.0 }\n",
            ),
        ],
    );
    let link = tmp.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let entry = link.join("foo.ri");
    let buffer = "module foo\nimport bar\nstructure def S { let x = g() }\n";
    let program = compile_program(
        &entry,
        buffer,
        &ModuleResolver::new(&real),
        &CfgSet::host_default(),
        &checker(),
    );

    let saved = real.join("foo.ri");
    assert_ne!(saved, entry, "NON-VACUITY: the two paths differ as written");
    assert!(
        program
            .sources
            .iter()
            .any(|s| s.module_key == "foo" && s.path == saved),
        "NON-VACUITY: the DAG compiled `foo` from the saved file, got {:?}",
        program.sources
    );
    assert!(
        with_code(&program, DiagnosticCode::ModulePathClaimedTwice).is_empty(),
        "got {:?}",
        program.entry().diagnostics
    );
}

/// The control: `foo.ri` on disk and no `foo/mod.ri`, with no import back to
/// the entry, is an ordinary entry.
#[test]
fn an_entry_on_disk_claims_its_path_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let buffer = "module foo\nimport bar\nstructure def S { let x = g() }\n";
    write_tree(
        dir,
        &[
            ("foo.ri", buffer),
            ("bar.ri", "module bar\npub fn g() -> Real { 1.0 }\n"),
        ],
    );
    let entry = dir.join("foo.ri");
    let program = compile_program(
        &entry,
        buffer,
        &entry_dir_resolver(&entry),
        &CfgSet::host_default(),
        &checker(),
    );
    assert!(
        program.modules.contains_key(&path("bar")),
        "NON-VACUITY: bar compiled"
    );
    assert!(
        with_code(&program, DiagnosticCode::ModulePathClaimedTwice).is_empty(),
        "got {:?}",
        program.entry().diagnostics
    );
}

/// The program provider holds an env for every module of the program, the
/// entry included, two hops and std alike.
#[test]
fn the_program_provider_has_every_module_env() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let main_source =
        "module main\nimport lib\nimport std.units\nstructure def Rig { sub w = Wrap() }\n";
    write_tree(
        dir,
        &[
            ("main.ri", main_source),
            (
                "lib.ri",
                "module lib\nimport deep\npub structure def Wrap { sub d = D() }\n",
            ),
            ("deep.ri", "module deep\npub structure def D { }\n"),
        ],
    );
    let entry = dir.join("main.ri");
    let program = compile_program(
        &entry,
        main_source,
        &entry_dir_resolver(&entry),
        &CfgSet::host_default(),
        &checker(),
    );
    for expected in ["lib", "deep", "std.units"] {
        assert!(
            program.modules.contains_key(&path(expected)),
            "NON-VACUITY: the program compiled {expected}"
        );
    }

    let envs = ModuleEnvs::of_program(&program, Some(stdlib_loader::load_stdlib));
    let mut paths: Vec<&ModulePath> = program.modules.keys().collect();
    paths.push(&program.entry().path);
    let mut distinct: Vec<std::rc::Rc<reify_compiler::ModuleEnv<'_>>> = Vec::new();
    for module in &paths {
        let env = envs
            .env(module)
            .unwrap_or_else(|u| panic!("{} has an env, got {u:?}", module.to_dotted()));
        assert_eq!(env.module(), *module);
        if !distinct.iter().any(|seen| std::rc::Rc::ptr_eq(seen, &env)) {
            distinct.push(env);
        }
    }
    assert_eq!(distinct.len(), program.modules.len() + 1);

    let lib = envs.env(&path("lib")).unwrap();
    assert_eq!(
        lib.type_names().structure("D"),
        Some(&DefRef::new(path("deep"), "D")),
        "lib's env binds its private import"
    );
}

/// Q5: what building every module's env of one program costs next to one
/// recompile of it on the GUI's compile path.
///
/// The program is a tempdir of three user modules (`main` imports `lib`, which
/// imports `deep`), each importing std modules, rather than
/// examples/module_visibility, whose two modules import no std module. It is
/// compiled by the call `compile_entry_program` in gui/src-tauri/src/engine.rs
/// makes: `program::compile_program_with_parsed_entry` with
/// `entry_dir_resolver(entry)`, `CfgSet::host_default()` (the GUI's `gui_cfg`)
/// and `reify_constraints::SimpleConstraintChecker`.
///
/// It prints both durations and their ratio and asserts no wall-clock bound
/// (the merge gate forbids one): Q5 asks for a report, not a fix.
#[test]
fn module_env_cost_of_one_recompile_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let main_source = "module main\nimport lib\nimport std.units\nimport std.joints\n\
                       structure def Rig { sub w = Wrap() }\n";
    write_tree(
        dir,
        &[
            ("main.ri", main_source),
            (
                "lib.ri",
                "module lib\nimport deep\nimport std.materials.mechanical\n\
                 pub structure def Wrap { sub d = D() }\n",
            ),
            (
                "deep.ri",
                "module deep\nimport std.units\npub structure def D { param l : Length = 1mm }\n",
            ),
        ],
    );
    let entry = dir.join("main.ri");
    let parsed = reify_syntax::parse(main_source, path("main"));
    assert!(
        parsed.errors.is_empty(),
        "fixture parses: {:?}",
        parsed.errors
    );
    let compile_once = || {
        compile_program_with_parsed_entry(
            &entry,
            main_source,
            &parsed,
            &entry_dir_resolver(&entry),
            &CfgSet::host_default(),
            &reify_constraints::SimpleConstraintChecker,
        )
    };

    // 1. Warm the stdlib cache.
    let warm = compile_once();
    let errors: Vec<_> = warm
        .entry()
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the fixture compiles cleanly: {errors:?}"
    );

    // 2. One recompile.
    let started = Instant::now();
    let program = compile_once();
    let recompile = started.elapsed();

    // 3. Every module's env, every table built.
    let started = Instant::now();
    let envs = ModuleEnvs::of_program(&program, Some(stdlib_loader::load_stdlib));
    let mut built = Vec::new();
    for module in program.modules.keys().chain([&program.entry().path]) {
        let env = envs
            .env(module)
            .unwrap_or_else(|u| panic!("{} has an env, got {u:?}", module.to_dotted()));
        env.build_every_table();
        built.push((module, env));
    }
    let env_cost = started.elapsed();

    eprintln!(
        "Q5: one recompile {recompile:?}; {} module envs with every table {env_cost:?}; \
         ratio {:.4}",
        built.len(),
        env_cost.as_secs_f64() / recompile.as_secs_f64(),
    );
    assert_eq!(built.len(), program.modules.len() + 1);
    for (module, env) in &built {
        assert_eq!(env.module(), *module);
    }
}
