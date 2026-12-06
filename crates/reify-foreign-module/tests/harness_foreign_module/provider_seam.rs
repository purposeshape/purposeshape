//! The provider seam and the reusable regeneration driver, kernel-free: a
//! test provider generates a fixture tree through `regenerate_under_lock`
//! into a temporary site.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;

use reify_core::ModulePath;
use reify_foreign_module::{
    ForeignError, ForeignImport, ForeignModuleProvider, FreshnessKey, GenerateError,
    GeneratedModule, GenerationInput, HeaderError, Integrity, Materialized, ReaderVersion,
    Sha256Digest, generate, regenerate_under_lock,
};

use crate::fixture_trees::{Fixture, OCCT_SONAME, REGENERATED_AT, freshness, module_key, small};

const REFLECTION: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];

/// Generates its fixture through `regenerate_under_lock`, logging the
/// freshness key of the previous module each production saw. Every
/// production first proves it runs under the generated directory's lock.
struct TestProvider {
    fixture: Fixture,
    productions: Arc<Mutex<Vec<Option<FreshnessKey>>>>,
}

impl TestProvider {
    fn new(fixture: Fixture) -> TestProvider {
        TestProvider {
            fixture,
            productions: Arc::default(),
        }
    }

    fn productions(&self) -> Vec<Option<FreshnessKey>> {
        self.productions.lock().unwrap().clone()
    }
}

impl ForeignModuleProvider for TestProvider {
    fn reader_version(&self) -> ReaderVersion {
        ReaderVersion { major: 7, minor: 8 }
    }

    fn materialize(&self, req: &ForeignImport) -> Result<Materialized, ForeignError> {
        regenerate_under_lock(req, |previous| {
            assert_directory_locked(&req.generated_path);
            self.productions
                .lock()
                .unwrap()
                .push(previous.map(GeneratedModule::freshness_key));
            let tree = self.fixture.tree();
            let source = req.source_path_from_generated()?;
            generate(&GenerationInput {
                tree: &tree,
                part_aabbs: &self.fixture.part_aabbs,
                module_key: &req.module_key,
                source: &source,
                freshness: &req.freshness,
                occt_soname: OCCT_SONAME,
                regenerated_at: REGENERATED_AT,
                previous,
            })
            .map_err(ForeignError::Generate)
        })
    }
}

/// A second open of the generated directory cannot take its lock: the
/// advisory lock is held by another open file, not merely by this thread.
fn assert_directory_locked(generated_path: &Path) {
    let directory = File::open(generated_path.parent().unwrap()).unwrap();
    match directory.try_lock() {
        Err(TryLockError::WouldBlock) => {}
        other => panic!("production runs without the directory lock: {other:?}"),
    }
}

/// `<tmp>/site.ri` importing `vendor/container.step`.
struct Site {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Site {
    fn new() -> Site {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().to_path_buf();
        std::fs::create_dir(root.join("vendor")).unwrap();
        std::fs::write(root.join("vendor/container.step"), b"ISO-10303-21;").unwrap();
        std::fs::write(root.join("site.ri"), b"module site\n").unwrap();
        Site { _dir: dir, root }
    }

    fn request(&self) -> ForeignImport {
        ForeignImport {
            importing_file: self.root.join("site.ri"),
            importing_module: ModulePath::from_dotted("site").unwrap(),
            literal_path: "vendor/container.step".to_string(),
            resolved_source_path: self.root.join("vendor/container.step"),
            generated_path: self.generated_path(),
            module_key: module_key(),
            freshness: freshness(),
        }
    }

    /// The same import after the source changed.
    fn stale_request(&self) -> ForeignImport {
        ForeignImport {
            freshness: FreshnessKey {
                source_sha256: Sha256Digest::of(b"an edited source"),
                ..freshness()
            },
            ..self.request()
        }
    }

    fn generated_path(&self) -> PathBuf {
        self.root.join("generated/container.ri")
    }

    fn generated_bytes(&self) -> Vec<u8> {
        std::fs::read(self.generated_path()).expect("the generated module exists")
    }
}

fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn parse_file(path: &Path) -> GeneratedModule {
    GeneratedModule::parse(&std::fs::read_to_string(path).unwrap()).expect("generated module")
}

#[test]
fn the_source_path_is_spelled_relative_to_the_generated_file() {
    let site = Site::new();
    assert_eq!(
        site.request().source_path_from_generated().unwrap(),
        "../vendor/container.step"
    );
}

#[test]
fn a_source_path_with_no_spelling_from_the_generated_file_is_a_typed_error() {
    let site = Site::new();
    let request = ForeignImport {
        generated_path: PathBuf::from("generated/container.ri"),
        ..site.request()
    };
    assert!(request.resolved_source_path.is_absolute());

    let error = request
        .source_path_from_generated()
        .expect_err("an absolute source has no path relative to a relative directory");
    assert_eq!(
        error,
        ForeignError::UnspellableSourcePath {
            path: request.resolved_source_path.clone(),
            generated_path: request.generated_path.clone(),
        }
    );
    assert_eq!(error.code(), "E_FOREIGN_SOURCE_PATH_UNSPELLABLE");
    let message = error.to_string();
    for path in [&request.resolved_source_path, &request.generated_path] {
        assert!(
            message.contains(&path.display().to_string()),
            "{} in {message}",
            path.display()
        );
    }
}

#[test]
fn a_missing_module_is_generated_from_no_previous_module() {
    let site = Site::new();
    let provider = TestProvider::new(small());
    let request = site.request();
    let materialized = provider.materialize(&request).expect("materializes");

    assert_eq!(provider.productions(), [None]);
    assert_eq!(materialized.generated_path, site.generated_path());
    assert!(materialized.delta.is_some());
    let module = parse_file(&site.generated_path());
    assert_eq!(module.integrity(), Integrity::Intact);
    assert!(module.is_current_for(&request));
    assert_eq!(file_names(&site.root.join("generated")), ["container.ri"]);
}

#[test]
fn a_current_module_is_left_alone() {
    let site = Site::new();
    let provider = TestProvider::new(small());
    let request = site.request();
    provider.materialize(&request).unwrap();
    let before = site.generated_bytes();

    let again = provider.materialize(&request).expect("materializes");
    assert_eq!(provider.productions().len(), 1, "no second production");
    assert_eq!(again.delta, None);
    assert_eq!(again.generated_path, site.generated_path());
    assert_eq!(site.generated_bytes(), before);
}

#[test]
fn a_current_module_checked_out_with_crlf_line_endings_is_left_alone() {
    let site = Site::new();
    let provider = TestProvider::new(small());
    let request = site.request();
    provider.materialize(&request).unwrap();
    let crlf = String::from_utf8(site.generated_bytes())
        .unwrap()
        .replace('\n', "\r\n");
    std::fs::write(site.generated_path(), &crlf).unwrap();

    let again = provider.materialize(&request).expect("materializes");
    assert_eq!(again.delta, None);
    assert_eq!(provider.productions().len(), 1, "no second production");
    assert_eq!(site.generated_bytes(), crlf.as_bytes());
}

#[test]
fn a_stale_module_is_regenerated_from_its_previous_self() {
    let site = Site::new();
    let provider = TestProvider::new(small());
    provider.materialize(&site.request()).unwrap();

    let stale = site.stale_request();
    let materialized = provider.materialize(&stale).expect("regenerates");
    assert_eq!(provider.productions(), [None, Some(freshness())]);
    assert!(materialized.delta.is_some());
    let module = parse_file(&site.generated_path());
    assert!(module.is_current_for(&stale));
    assert!(!module.is_current_for(&site.request()));
    assert_eq!(file_names(&site.root.join("generated")), ["container.ri"]);
}

#[test]
fn a_module_under_another_module_key_is_stale() {
    let site = Site::new();
    let provider = TestProvider::new(small());
    provider.materialize(&site.request()).unwrap();

    let moved = ForeignImport {
        module_key: ModulePath::from_dotted("site.generated.crate_2").unwrap(),
        ..site.request()
    };
    provider.materialize(&moved).expect("regenerates");
    assert_eq!(provider.productions(), [None, Some(freshness())]);
    let module = parse_file(&site.generated_path());
    assert_eq!(module.module_key(), &moved.module_key);
    assert!(module.is_current_for(&moved));
}

#[test]
fn an_edited_module_is_never_overwritten() {
    let site = Site::new();
    let provider = TestProvider::new(small());
    provider.materialize(&site.request()).unwrap();
    let text = String::from_utf8(site.generated_bytes()).unwrap();
    let edited = text.replacen("sub corner_casting_1 =", "sub corner_casting_7 =", 1);
    assert_ne!(edited, text);
    std::fs::write(site.generated_path(), &edited).unwrap();

    for request in [site.request(), site.stale_request()] {
        let error = provider
            .materialize(&request)
            .expect_err("an edited module is refused");
        match &error {
            ForeignError::GeneratedModuleEdited { path } => {
                assert_eq!(path, &site.generated_path())
            }
            other => panic!("expected GeneratedModuleEdited, got {other:?}"),
        }
        assert_eq!(error.code(), "E_GENERATED_MODULE_EDITED");
        assert!(
            error
                .to_string()
                .contains(&site.generated_path().display().to_string()),
            "{error}"
        );
    }
    assert_eq!(
        provider.productions().len(),
        1,
        "no production after the edit"
    );
    assert_eq!(site.generated_bytes(), edited.as_bytes());
}

#[test]
fn a_foreign_file_at_the_generated_path_is_never_overwritten() {
    let site = Site::new();
    std::fs::create_dir(site.root.join("generated")).unwrap();
    let hand_written = "module site.generated.container\n\npub structure def Assembly {\n}\n";
    std::fs::write(site.generated_path(), hand_written).unwrap();
    let provider = TestProvider::new(small());

    let error = provider
        .materialize(&site.request())
        .expect_err("a foreign file is refused");
    match &error {
        ForeignError::GeneratedModuleUnreadable { path, error } => {
            assert_eq!(path, &site.generated_path());
            assert_eq!(error, &HeaderError::NoHeader);
        }
        other => panic!("expected GeneratedModuleUnreadable, got {other:?}"),
    }
    assert!(provider.productions().is_empty());
    assert_eq!(site.generated_bytes(), hand_written.as_bytes());
}

#[test]
fn a_production_error_leaves_the_existing_module_untouched() {
    let site = Site::new();
    TestProvider::new(small())
        .materialize(&site.request())
        .unwrap();
    let before = site.generated_bytes();

    let mut reflected = small();
    reflected.components_mut("Container")[5].location.rotation = REFLECTION;
    let error = TestProvider::new(reflected)
        .materialize(&site.stale_request())
        .expect_err("a reflection cannot be generated");
    assert!(
        matches!(
            &error,
            ForeignError::Generate(GenerateError::ImproperPlacement { .. })
        ),
        "{error:?}"
    );
    assert_eq!(error.code(), "E_STEP_IMPROPER_PLACEMENT");
    assert_eq!(site.generated_bytes(), before);
    assert_eq!(file_names(&site.root.join("generated")), ["container.ri"]);
}

#[test]
fn a_provider_is_a_shareable_trait_object() {
    let site = Site::new();
    let provider: Box<dyn ForeignModuleProvider> = Box::new(TestProvider::new(small()));
    assert_eq!(
        provider.reader_version(),
        ReaderVersion { major: 7, minor: 8 }
    );
    let request = site.request();
    let materialized = thread::spawn(move || provider.materialize(&request))
        .join()
        .expect("the provider thread finishes")
        .expect("materializes");
    assert_eq!(materialized.generated_path, site.generated_path());
}

#[test]
fn concurrent_regenerations_of_one_module_produce_once() {
    let site = Site::new();
    let provider = Arc::new(TestProvider::new(small()));
    provider.materialize(&site.request()).unwrap();

    let stale = site.stale_request();
    let barrier = Arc::new(Barrier::new(2));
    let racers: Vec<_> = (0..2)
        .map(|_| {
            let provider = Arc::clone(&provider);
            let barrier = Arc::clone(&barrier);
            let request = stale.clone();
            thread::spawn(move || {
                barrier.wait();
                provider.materialize(&request)
            })
        })
        .collect();
    let results: Vec<Materialized> = racers
        .into_iter()
        .map(|racer| racer.join().unwrap().expect("materializes"))
        .collect();

    assert_eq!(
        provider.productions(),
        [None, Some(freshness())],
        "the second racer found the module current under the lock"
    );
    assert_eq!(
        results
            .iter()
            .filter(|result| result.delta.is_some())
            .count(),
        1
    );
    let module = parse_file(&site.generated_path());
    assert_eq!(module.integrity(), Integrity::Intact);
    assert!(module.is_current_for(&stale));
    assert_eq!(file_names(&site.root.join("generated")), ["container.ri"]);
}
