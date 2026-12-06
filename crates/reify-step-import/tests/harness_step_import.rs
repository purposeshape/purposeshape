//! The OCCT STEP import provider over α's real fixtures: read, measured,
//! generated and written end to end. The header carries the host's OCCT
//! SONAME, so these tests assert structure, not bytes (the byte goldens are
//! reify-foreign-module's, over kernel-free trees).
#![cfg(has_occt)]

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTimeError, UNIX_EPOCH};

use reify_core::ModulePath;
use reify_foreign_module::{
    ForeignError, ForeignImport, ForeignModuleProvider, FreshnessKey, GENERATOR_VERSION,
    GenerateWarning, GeneratedModule, Integrity, ReaderVersion, Sha256Digest,
};
use reify_ir::ProductRef;
use reify_step_import::StepImportProvider;

const MODULE_KEY: &str = "site.generated.container";

fn fixed_clock() -> Result<String, SystemTimeError> {
    Ok("2026-12-04T00:00:00Z".to_string())
}

/// A system clock set to 1969-12-31T23:59:59Z.
fn pre_epoch_clock() -> Result<String, SystemTimeError> {
    let before = UNIX_EPOCH - Duration::from_secs(1);
    Err(before
        .duration_since(UNIX_EPOCH)
        .expect_err("1969 is before the epoch"))
}

fn provider() -> StepImportProvider {
    StepImportProvider::with_clock(fixed_clock).expect("an OCCT build has a STEP provider")
}

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
        .join("../reify-kernel-occt/tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// `<tmp>/site.ri` importing `<tmp>/vendor/container.step`.
struct Site {
    _dir: tempfile::TempDir,
    root: PathBuf,
    source: Vec<u8>,
}

impl Site {
    fn with_source(source: Vec<u8>) -> Site {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().to_path_buf();
        std::fs::create_dir(root.join("vendor")).unwrap();
        std::fs::write(root.join("vendor/container.step"), &source).unwrap();
        std::fs::write(root.join("site.ri"), b"module site\n").unwrap();
        Site {
            _dir: dir,
            root,
            source,
        }
    }

    fn with_fixture(name: &str) -> Site {
        Site::with_source(fixture_bytes(name))
    }

    fn request(&self, provider: &StepImportProvider) -> ForeignImport {
        ForeignImport {
            importing_file: self.root.join("site.ri"),
            importing_module: ModulePath::from_dotted("site").unwrap(),
            literal_path: "vendor/container.step".to_string(),
            resolved_source_path: self.root.join("vendor/container.step"),
            generated_path: self.generated_path(),
            module_key: ModulePath::from_dotted(MODULE_KEY).unwrap(),
            freshness: FreshnessKey {
                source_sha256: self.digest(),
                generator: GENERATOR_VERSION,
                reader: provider.reader_version(),
            },
        }
    }

    fn digest(&self) -> Sha256Digest {
        Sha256Digest::of(&self.source)
    }

    fn generated_path(&self) -> PathBuf {
        self.root.join("generated/container.ri")
    }

    fn generated_text(&self) -> String {
        std::fs::read_to_string(self.generated_path()).expect("the generated module exists")
    }
}

/// The lines between `pub structure def <name> {` and its closing `}`.
fn structure_block<'t>(text: &'t str, name: &str) -> Vec<&'t str> {
    let opening = format!("pub structure def {name} {{");
    let mut lines = text.lines().skip_while(|line| *line != opening);
    assert!(lines.next().is_some(), "no `{opening}` in:\n{text}");
    lines.take_while(|line| *line != "}").collect()
}

fn sub_names(block: &[&str]) -> Vec<String> {
    block
        .iter()
        .filter_map(|line| line.trim_start().strip_prefix("sub "))
        .map(|rest| rest.split(' ').next().unwrap().to_string())
        .collect()
}

/// α pins the fixtures' rotations to this tolerance; the STEP text carries
/// rotation noise near 1e-13.
const ROTATION_TOLERANCE: f64 = 1e-9;

/// The three columns a pose's `orient_basis(dir(…), dir(…), dir(…))` prints.
fn basis_columns(pose_line: &str) -> [[f64; 3]; 3] {
    let (_, basis) = pose_line
        .split_once("orient_basis(")
        .unwrap_or_else(|| panic!("no orient_basis in {pose_line}"));
    let columns: Vec<[f64; 3]> = basis
        .split("dir(")
        .skip(1)
        .take(3)
        .map(|direction| {
            let (components, _) = direction.split_once(')').unwrap();
            let components: Vec<f64> = components
                .split(", ")
                .map(|component| component.parse().unwrap())
                .collect();
            components.try_into().unwrap()
        })
        .collect();
    columns.try_into().unwrap()
}

fn sub_line<'t>(block: &[&'t str], id: &str) -> &'t str {
    let prefix = format!("    sub {id} = ");
    block
        .iter()
        .copied()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no sub {id} in {block:#?}"))
}

#[test]
fn the_small_fixture_materializes_a_current_module() {
    let site = Site::with_fixture("step_assembly_small.step");
    let provider = provider();
    let request = site.request(&provider);
    let materialized = provider.materialize(&request).expect("materializes");
    assert_eq!(materialized.generated_path, site.generated_path());
    assert!(materialized.delta.is_some());

    let text = site.generated_text();
    let module = GeneratedModule::parse(&text).expect("a generated module");
    assert_eq!(module.integrity(), Integrity::Intact);
    assert!(module.is_current_for(&request));
    let soname = reify_kernel_occt::occt_soname().expect("an OCCT build links a SONAME");
    assert_eq!(module.header().occt_soname, soname);
    let linked: ReaderVersion = soname.parse().expect("the SONAME starts with major.minor");
    assert_eq!(provider.reader_version(), linked);
    assert_eq!(module.header().reader, linked);

    let casting = module
        .identity()
        .products
        .iter()
        .find(|record| record.product.name == "CornerCasting")
        .expect("a CornerCasting product record");
    let diagonal = casting.diagonal_mm.expect("CornerCasting has an extent");
    let expected = (178.0_f64.powi(2) + 162.0_f64.powi(2) + 118.0_f64.powi(2)).sqrt();
    assert!(
        (diagonal - expected).abs() <= 1e-3,
        "the kernel-measured bound {diagonal} mm, expected {expected} mm"
    );

    let hex = site.digest().to_string();
    assert!(
        text.contains(&format!(
            "step_solid(\"../vendor/container.step\", \"CornerCasting#1\", \"{hex}\")"
        )),
        "{text}"
    );
    assert!(
        text.contains("    sub body_2 = Weldment__Body2()\n"),
        "{text}"
    );
    assert_eq!(
        sub_names(&structure_block(&text, "Assembly")),
        [
            "corner_casting_1",
            "corner_casting_2",
            "corner_casting_3",
            "corner_casting_4",
            "side_wall_1",
            "weldment_1",
            "source"
        ]
    );
    assert!(
        sub_names(&structure_block(&text, "Flat"))
            .iter()
            .any(|id| id == "side_wall_1__rail_1")
    );
    let parsed = reify_syntax::parse(&text, ModulePath::from_dotted(MODULE_KEY).unwrap());
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
}

#[test]
fn an_unchanged_source_is_not_regenerated_and_regeneration_is_deterministic() {
    let site = Site::with_fixture("step_assembly_small.step");
    let provider = provider();
    let request = site.request(&provider);
    provider.materialize(&request).unwrap();
    let first = site.generated_text();

    let again = provider.materialize(&request).expect("materializes");
    assert_eq!(again.delta, None);
    assert_eq!(site.generated_text(), first);

    std::fs::remove_file(site.generated_path()).unwrap();
    provider.materialize(&request).expect("regenerates");
    assert!(
        site.generated_text() == first,
        "the same source and clock reproduce the same bytes"
    );
}

#[test]
fn the_rotated_fixture_omits_its_zero_solid_product_and_poses_its_rotations() {
    let site = Site::with_fixture("step_assembly_rotated.step");
    let provider = provider();
    provider
        .materialize(&site.request(&provider))
        .expect("materializes");
    let text = site.generated_text();

    assert!(!text.contains("structure def Label"), "{text}");
    let warnings = GeneratedModule::parse(&text).unwrap().warnings();
    let label = ProductRef {
        name: "Label".to_string(),
        dedupe_index: 1,
    };
    assert_eq!(warnings, [GenerateWarning::ProductNoSolids(label)]);
    assert_eq!(warnings[0].code(), "W_STEP_PRODUCT_NO_SOLIDS");

    let hinge = sub_line(&structure_block(&text, "Frame"), "hinge_1");
    let (sin30, cos30) = 30.0_f64.to_radians().sin_cos();
    let rx30 = [[1.0, 0.0, 0.0], [0.0, cos30, sin30], [0.0, -sin30, cos30]];
    let printed = basis_columns(hinge);
    for (column, expected) in printed.iter().zip(&rx30) {
        for (actual, expected) in column.iter().zip(expected) {
            assert!(
                (actual - expected).abs() <= ROTATION_TOLERANCE,
                "Hinge-1 carries the Rx30 basis: {hinge}"
            );
        }
    }
    for (structure, address) in [("Pin", "Pin#1"), ("Pin_2", "Pin#2")] {
        let block = structure_block(&text, structure);
        assert_eq!(block.len(), 1, "{block:#?}");
        assert!(block[0].contains(&format!("\"{address}\"")), "{block:#?}");
    }
}

#[test]
fn an_edited_module_is_refused_and_left_unchanged() {
    let site = Site::with_fixture("step_assembly_small.step");
    let provider = provider();
    let request = site.request(&provider);
    provider.materialize(&request).unwrap();
    let edited =
        site.generated_text()
            .replacen("sub corner_casting_1 =", "sub corner_casting_7 =", 1);
    std::fs::write(site.generated_path(), &edited).unwrap();

    let error = provider
        .materialize(&request)
        .expect_err("an edited module is refused");
    assert!(
        matches!(&error, ForeignError::GeneratedModuleEdited { path } if *path == site.generated_path()),
        "{error:?}"
    );
    assert_eq!(site.generated_text(), edited);
}

#[test]
fn an_unreadable_source_is_a_typed_error_naming_it() {
    let site = Site::with_source(b"this is not a STEP file\n".to_vec());
    let provider = provider();
    let request = site.request(&provider);

    let error = provider
        .materialize(&request)
        .expect_err("garbage is not a STEP document");
    assert!(
        matches!(&error, ForeignError::SourceUnreadable { path, .. } if *path == request.resolved_source_path),
        "{error:?}"
    );
    assert!(
        error
            .to_string()
            .contains(&request.resolved_source_path.display().to_string()),
        "{error}"
    );
    assert!(!site.generated_path().exists());
}

#[test]
fn a_clock_before_1970_is_a_typed_error_not_an_epoch_stamp() {
    let site = Site::with_fixture("step_assembly_small.step");
    let provider =
        StepImportProvider::with_clock(pre_epoch_clock).expect("an OCCT build has a provider");
    let error = provider
        .materialize(&site.request(&provider))
        .expect_err("no regeneration can be stamped");
    assert!(
        matches!(&error, ForeignError::Unavailable { detail } if detail.contains("1970")),
        "{error:?}"
    );
    assert_eq!(error.code(), "E_FOREIGN_PROVIDER_UNAVAILABLE");
    assert!(!site.generated_path().exists());
}
