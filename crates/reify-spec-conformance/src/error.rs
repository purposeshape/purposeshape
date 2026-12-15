//! The harness error vocabulary.
//!
//! Every variant names the fixture (or corpus path) it is about by its full
//! repo-relative path, so a gate's stderr is actionable without a second
//! lookup (fixtures README: cite a fixture by full repo-relative path).

use std::fmt;

/// Why a cited anchor does not resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorProblem {
    /// No `<!-- sc-anchor: … -->` line in the spec carries the id.
    Missing,
    /// The id is retired in `docs/reify-language-spec.tombstones`.
    Tombstoned,
}

/// A fixture, corpus or artifact the harness cannot accept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HarnessError {
    /// A `//@` key outside the directive vocabulary (`fixture.rs` `KEYS`).
    UnknownDirective {
        file: String,
        key: String,
        line: usize,
    },
    /// A `//@` line that breaks the line grammar, or a value its key rejects.
    MalformedDirective {
        file: String,
        line: usize,
        why: String,
    },
    /// A non-repeatable key given twice.
    DuplicateDirective {
        file: String,
        key: String,
        line: usize,
    },
    /// A required key absent from the directive block.
    MissingDirective { file: String, key: String },
    /// A `//@` line after the first source line.
    MisplacedDirective { file: String, line: usize },
    /// A `//~` that fits neither the trailing nor the standalone grammar.
    MalformedAnnotation {
        file: String,
        line: usize,
        why: String,
    },
    /// A standalone `//~` with no source line before it to bind to.
    UnboundAnnotation { file: String, line: usize },
    /// `//~ ERROR` with a `W_` mnemonic, or `//~ WARN` with an `E_` one.
    SeverityPrefixMismatch {
        file: String,
        line: usize,
        severity: String,
        mnemonic: String,
    },
    /// A mnemonic `reify_core::DiagnosticCode::from_mnemonic` does not know.
    UnknownMnemonic {
        file: String,
        mnemonic: String,
        line: usize,
    },
    /// A cited anchor that is not live in the spec.
    UnresolvedAnchor {
        file: String,
        anchor: String,
        kind: AnchorProblem,
    },
    /// A directive combination the fixture format forbids.
    ShapeViolation { file: String, rule: String },
    /// A malformed line in a committed artifact (the tombstone sidecar, the
    /// divergence baseline, the manifest).
    MalformedArtifact {
        path: String,
        line: usize,
        why: String,
    },
    /// A corpus-tree or artifact placement the harness rejects.
    Layout { path: String, why: String },
    /// A file the harness could not read or write.
    Io { path: String, err: String },
}

impl fmt::Display for HarnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HarnessError::UnknownDirective { file, key, line } => {
                write!(f, "unknown directive key `{key}` in {file}:{line}")
            }
            HarnessError::MalformedDirective { file, line, why } => {
                write!(f, "malformed directive in {file}:{line}: {why}")
            }
            HarnessError::DuplicateDirective { file, key, line } => {
                write!(f, "duplicate directive `{key}` in {file}:{line}")
            }
            HarnessError::MissingDirective { file, key } => {
                write!(f, "missing required directive `{key}` in {file}")
            }
            HarnessError::MisplacedDirective { file, line } => write!(
                f,
                "misplaced directive in {file}:{line}: `//@` lines belong in the header, \
                 before the first source line"
            ),
            HarnessError::MalformedAnnotation { file, line, why } => {
                write!(f, "malformed annotation in {file}:{line}: {why}")
            }
            HarnessError::UnboundAnnotation { file, line } => write!(
                f,
                "unbound annotation in {file}:{line}: a standalone `//~` needs a source line before it"
            ),
            HarnessError::SeverityPrefixMismatch {
                file,
                line,
                severity,
                mnemonic,
            } => write!(
                f,
                "annotation in {file}:{line}: `{severity}` does not match mnemonic `{mnemonic}` \
                 (ERROR takes E_*, WARN takes W_*)"
            ),
            HarnessError::UnknownMnemonic {
                file,
                mnemonic,
                line,
            } => write!(
                f,
                "unknown diagnostic mnemonic `{mnemonic}` in {file}:{line} \
                 (not in DiagnosticCode::MNEMONICS)"
            ),
            HarnessError::UnresolvedAnchor { file, anchor, kind } => match kind {
                AnchorProblem::Missing => {
                    write!(f, "anchor `{anchor}` cited in {file} is not in the spec")
                }
                AnchorProblem::Tombstoned => {
                    write!(f, "anchor `{anchor}` cited in {file} is tombstoned")
                }
            },
            HarnessError::ShapeViolation { file, rule } => {
                write!(f, "fixture shape violation in {file}: {rule}")
            }
            HarnessError::MalformedArtifact { path, line, why } => {
                write!(f, "malformed line in {path}:{line}: {why}")
            }
            HarnessError::Layout { path, why } => write!(f, "corpus layout error at {path}: {why}"),
            HarnessError::Io { path, err } => write!(f, "cannot access {path}: {err}"),
        }
    }
}

impl std::error::Error for HarnessError {}
