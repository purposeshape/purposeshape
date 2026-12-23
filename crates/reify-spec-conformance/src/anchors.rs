//! The spec anchor index: which `sc-XXXXXX` ids are live in
//! `docs/reify-language-spec.md` and which are retired in its tombstone
//! sidecar. A fixture cites clauses by these opaque ids, never by section
//! number (PRD §8.1), so resolution is by literal id only.
//!
//! The well-formedness of the substrate itself (uniqueness, placement,
//! deletion-needs-tombstone) is `scripts/spec-anchor-lint.sh`'s gate; this
//! index only reads it, with the same line grammar and the same fail-closed
//! stance on an absent sidecar.

use std::collections::BTreeSet;
use std::path::Path;

use crate::error::HarnessError;

/// The spec, repo-relative.
pub const SPEC_PATH: &str = "docs/reify-language-spec.md";
/// The retired-id sidecar, repo-relative.
pub const TOMBSTONES_PATH: &str = "docs/reify-language-spec.tombstones";

/// How a cited id resolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorStatus {
    Live,
    Tombstoned,
    Missing,
}

/// Live and retired anchor ids.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnchorIndex {
    live: BTreeSet<String>,
    tombstoned: BTreeSet<String>,
}

/// `sc-[0-9a-f]{6}`.
pub fn is_anchor_id(s: &str) -> bool {
    s.len() == 9
        && s.starts_with("sc-")
        && s.as_bytes()[3..]
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}

/// The id an anchor line carries: the whole line is exactly
/// `<!-- sc-anchor: sc-XXXXXX -->`, unindented. The ONE recognizer of the
/// anchor line grammar; callers walk the spec through [`unfenced_lines`], since
/// an anchor-shaped line inside a fence is an example, not an anchor.
pub fn anchor_on_line(line: &str) -> Option<&str> {
    line.strip_prefix("<!-- sc-anchor: ")
        .and_then(|r| r.strip_suffix(" -->"))
        .filter(|id| is_anchor_id(id))
}

/// `(1-based line, text)` for every spec line outside a ```` ``` ```` or
/// `~~~` fence. A fence delimiter line toggles the fence and is itself not
/// yielded.
pub fn unfenced_lines(spec: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut in_fence = false;
    spec.lines().enumerate().filter_map(move |(idx, line)| {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            return None;
        }
        (!in_fence).then_some((idx + 1, line))
    })
}

impl AnchorIndex {
    /// Build the index from the spec text and the tombstone sidecar text.
    pub fn parse(spec: &str, tombstones: &str) -> Result<AnchorIndex, Vec<HarnessError>> {
        let live: BTreeSet<String> = unfenced_lines(spec)
            .filter_map(|(_, line)| anchor_on_line(line))
            .map(str::to_string)
            .collect();

        let mut tombstoned = BTreeSet::new();
        let mut errors = Vec::new();
        for (idx, line) in tombstones.lines().enumerate() {
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            match parse_tombstone_row(line) {
                Ok(id) => {
                    tombstoned.insert(id.to_string());
                }
                Err(why) => errors.push(HarnessError::MalformedArtifact {
                    path: TOMBSTONES_PATH.to_string(),
                    line: idx + 1,
                    why,
                }),
            }
        }
        if errors.is_empty() {
            Ok(AnchorIndex { live, tombstoned })
        } else {
            Err(errors)
        }
    }

    /// Read `SPEC_PATH` and `TOMBSTONES_PATH` under `repo_root`. An absent
    /// sidecar is an error, never an empty retired set.
    pub fn load(repo_root: &Path) -> Result<AnchorIndex, Vec<HarnessError>> {
        let read = |rel: &str| {
            std::fs::read_to_string(repo_root.join(rel)).map_err(|e| {
                vec![HarnessError::Io {
                    path: rel.to_string(),
                    err: e.to_string(),
                }]
            })
        };
        let spec = read(SPEC_PATH)?;
        let tombstones = read(TOMBSTONES_PATH)?;
        AnchorIndex::parse(&spec, &tombstones)
    }

    /// Resolve a cited id by its literal text.
    pub fn resolve(&self, id: &str) -> AnchorStatus {
        if self.live.contains(id) {
            AnchorStatus::Live
        } else if self.tombstoned.contains(id) {
            AnchorStatus::Tombstoned
        } else {
            AnchorStatus::Missing
        }
    }
}

#[cfg(test)]
impl AnchorIndex {
    /// The index built from in-memory texts, for other modules' unit tests.
    pub(crate) fn in_memory(
        spec: &str,
        tombstones: &str,
    ) -> Result<AnchorIndex, Vec<HarnessError>> {
        AnchorIndex::parse(spec, tombstones)
    }
}

/// `sc-XXXXXX <YYYY-MM-DD> <reason>`, single-space separated → the id.
fn parse_tombstone_row(line: &str) -> Result<&str, String> {
    let mut parts = line.splitn(3, ' ');
    let id = parts.next().unwrap_or_default();
    let date = parts.next().unwrap_or_default();
    let reason = parts.next().unwrap_or_default();
    if !is_anchor_id(id) {
        return Err(format!("`{id}` is not an sc-[0-9a-f]{{6}} id"));
    }
    if !is_plausible_date(date) {
        return Err(format!("`{date}` is not a YYYY-MM-DD retirement date"));
    }
    if reason.trim().is_empty() {
        return Err(format!("tombstone for {id} has no reason"));
    }
    Ok(id)
}

fn is_plausible_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<u32> {
        let part = &s[r];
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    matches!(
        (digits(0..4), digits(5..7), digits(8..10)),
        (Some(_), Some(m), Some(d)) if (1..=12).contains(&m) && (1..=31).contains(&d)
    )
}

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
        let idx = AnchorIndex::parse(SPEC, TOMBSTONES).expect("valid texts");
        for id in ["sc-000a01", "sc-f3d1cd"] {
            assert_eq!(idx.resolve(id), AnchorStatus::Live, "{id}");
        }
        for (id, why) in [
            ("sc-ffffff", "fenced"),
            ("sc-0b0b0b", "indented"),
            ("sc-abcdef", "prose"),
        ] {
            assert_eq!(idx.resolve(id), AnchorStatus::Missing, "{id}: {why}");
        }
    }

    #[test]
    fn tombstone_rows_give_the_retired_set() {
        let idx = AnchorIndex::parse(SPEC, TOMBSTONES).expect("valid texts");
        for id in ["sc-0dead0", "sc-0dead1"] {
            assert_eq!(idx.resolve(id), AnchorStatus::Tombstoned, "{id}");
        }
        assert_eq!(
            idx.resolve("sc-111111"),
            AnchorStatus::Missing,
            "a header comment is not a tombstone row"
        );
    }

    #[test]
    fn resolve_is_by_literal_id() {
        let idx = AnchorIndex::parse(SPEC, TOMBSTONES).expect("valid texts");
        assert_eq!(idx.resolve("sc-f3d1cd"), AnchorStatus::Live);
        assert_eq!(idx.resolve("sc-0dead1"), AnchorStatus::Tombstoned);
        assert_eq!(idx.resolve("sc-abcdef"), AnchorStatus::Missing);
        assert_eq!(idx.resolve("sc-ffffff"), AnchorStatus::Missing, "fenced");
        assert_eq!(idx.resolve("sc-0b0b0b"), AnchorStatus::Missing, "indented");
        assert_eq!(
            idx.resolve("9.2.2"),
            AnchorStatus::Missing,
            "never a section number"
        );
    }

    #[test]
    fn malformed_tombstone_rows_name_their_line() {
        for (text, bad_line) in [
            ("sc-0dead0 2026-08-27\n", 1),         // no reason
            ("# c\nsc-XYZ 2026-08-27 why\n", 2),   // bad id
            ("\n\nsc-0dead0 27-08-2026 why\n", 3), // bad date
            ("sc-0dead0 2026-13-01 why\n", 1),     // implausible month
            ("sc-0dead0  2026-08-27 why\n", 1),    // double space
        ] {
            let errs = AnchorIndex::parse(SPEC, text).expect_err(text);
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
        assert_eq!(idx.resolve("sc-f3d1cd"), AnchorStatus::Live);
    }

    #[test]
    fn anchor_on_line_recognizes_exactly_the_anchor_line() {
        assert_eq!(
            anchor_on_line("<!-- sc-anchor: sc-f3d1cd -->"),
            Some("sc-f3d1cd")
        );
        for (line, why) in [
            ("  <!-- sc-anchor: sc-f3d1cd -->", "indented"),
            ("<!-- sc-anchor: sc-f3d1cd --> trailing", "trailing text"),
            ("<!-- sc-anchor: sc-F3D1CD -->", "upper-case hex"),
            ("<!-- sc-anchor: sc-f3d1c -->", "five hex digits"),
            ("<!--  sc-anchor: sc-f3d1cd -->", "double space"),
            ("Prose naming sc-f3d1cd inline.", "prose"),
            ("", "blank"),
        ] {
            assert_eq!(anchor_on_line(line), None, "{why}: {line:?}");
        }
    }

    #[test]
    fn unfenced_lines_skip_fences_and_their_delimiters() {
        let text = "a\n```text\nb\n```\nc\n~~~\nd\n~~~\ne\n";
        let lines: Vec<(usize, &str)> = unfenced_lines(text).collect();
        assert_eq!(lines, vec![(1, "a"), (5, "c"), (9, "e")]);
    }

    #[test]
    fn parse_builds_the_index_load_builds() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("docs")).unwrap();
        std::fs::write(dir.path().join(SPEC_PATH), SPEC).unwrap();
        std::fs::write(dir.path().join(TOMBSTONES_PATH), TOMBSTONES).unwrap();
        let loaded = AnchorIndex::load(dir.path()).expect("valid texts on disk");
        let parsed = AnchorIndex::parse(SPEC, TOMBSTONES).expect("valid texts");
        assert_eq!(parsed, loaded);
        assert_eq!(parsed.resolve("sc-f3d1cd"), AnchorStatus::Live);
        assert_eq!(parsed.resolve("sc-0dead0"), AnchorStatus::Tombstoned);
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
