//! The freshness key (D4): a generated module is current for an import iff
//! the key recorded in its header equals the key the importer computes now.

use crate::digest::Sha256Digest;
use crate::version::ReaderVersion;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FreshnessKey {
    pub source_sha256: Sha256Digest,
    pub generator: u32,
    pub reader: ReaderVersion,
}
