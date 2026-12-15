#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::HarnessError;

    const SPEC: &str = "\
# Spec

<!-- sc-anchor: sc-f3d1cd -->
Comparison operators yield Bool.

<!-- sc-anchor: sc-000a01 -->
### 9.2.3 Another clause

```text
<!-- sc-anchor: sc-ffffff -->
```
Prose naming sc-abcdef inline is not an anchor.
  <!-- sc-anchor: sc-0b0b0b -->
";

    const TOMBSTONES: &str = "\
# header comment naming sc-111111 is ignored

sc-0dead0 2026-08-27 superseded by sc-f3d1cd
# interleaved comment
sc-0dead1 2026-09-01 clause dropped
";

    #[test]
    fn live_set_is_exact_anchor_lines_outside_fences() {
        let idx = AnchorIndex::from_texts(SPEC, TOMBSTONES).expect("valid texts");
        let live: Vec<&str> = idx.live().iter().map(String::as_str).collect();
        assert_eq!(live, vec!["sc-000a01", "sc-f3d1cd"]);
    }

    #[test]
    fn tombstone_rows_give_the_retired_set() {
        let idx = AnchorIndex::from_texts(SPEC, TOMBSTONES).expect("valid texts");
        let dead: Vec<&str> = idx.tombstoned().iter().map(String::as_str).collect();
        assert_eq!(dead, vec!["sc-0dead0", "sc-0dead1"]);
    }

    #[test]
    fn resolve_is_by_literal_id() {
        let idx = AnchorIndex::from_texts(SPEC, TOMBSTONES).expect("valid texts");
        assert_eq!(idx.resolve("sc-f3d1cd"), AnchorStatus::Live);
        assert_eq!(idx.resolve("sc-0dead1"), AnchorStatus::Tombstoned);
        assert_eq!(idx.resolve("sc-abcdef"), AnchorStatus::Missing);
        assert_eq!(idx.resolve("sc-ffffff"), AnchorStatus::Missing, "fenced");
        assert_eq!(idx.resolve("sc-0b0b0b"), AnchorStatus::Missing, "indented");
        assert_eq!(idx.resolve("9.2.2"), AnchorStatus::Missing, "never a section number");
    }

    #[test]
    fn malformed_tombstone_rows_name_their_line() {
        for (text, bad_line) in [
            ("sc-0dead0 2026-08-27\n", 1),                // no reason
            ("# c\nsc-XYZ 2026-08-27 why\n", 2),          // bad id
            ("\n\nsc-0dead0 27-08-2026 why\n", 3),        // bad date
            ("sc-0dead0 2026-13-01 why\n", 1),            // implausible month
            ("sc-0dead0  2026-08-27 why\n", 1),           // double space
        ] {
            let errs = AnchorIndex::from_texts(SPEC, text).expect_err(text);
            assert_eq!(errs.len(), 1, "{text:?}: {errs:#?}");
            match &errs[0] {
                HarnessError::MalformedArtifact { path, line, .. } => {
                    assert_eq!(path, TOMBSTONES_PATH);
                    assert_eq!(*line, bad_line, "{text:?}");
                }
                other => panic!("{text:?}: expected MalformedArtifact, got {other:?}"),
            }
        }
    }

    #[test]
    fn load_reads_the_real_spec_and_sidecar() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let idx = AnchorIndex::load(&root).expect("the real anchor substrate loads");
        assert!(!idx.live().is_empty());
        assert_eq!(idx.resolve("sc-f3d1cd"), AnchorStatus::Live);
    }

    #[test]
    fn load_fails_closed_on_an_absent_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("docs")).unwrap();
        std::fs::write(dir.path().join(SPEC_PATH), SPEC).unwrap();
        let errs = AnchorIndex::load(dir.path()).expect_err("absent sidecar");
        assert!(
            matches!(&errs[0], HarnessError::Io { path, .. } if path == TOMBSTONES_PATH),
            "{errs:#?}"
        );
    }
}
