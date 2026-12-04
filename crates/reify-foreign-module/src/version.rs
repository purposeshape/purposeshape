//! The two versions a generated module's freshness depends on besides its
//! source digest (D4): the reader that produced the product tree, and the
//! generator that turned it into text.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The version of the generator's emitted text. Bump it whenever identical
/// inputs would produce different text, so every committed module goes stale.
pub const GENERATOR_VERSION: u32 = 1;

/// The reader's `major.minor`; a patch release must not invalidate modules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ReaderVersion {
    pub major: u32,
    pub minor: u32,
}

impl fmt::Display for ReaderVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// Text that is not `major.minor` optionally followed by more `.number` parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReaderVersionParseError {
    pub input: String,
}

impl fmt::Display for ReaderVersionParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is not a reader version (expected major.minor, e.g. \"7.8\" or \"7.9.3\")",
            self.input
        )
    }
}

impl std::error::Error for ReaderVersionParseError {}

/// Accepts `M.m` and `M.m.p…` (an OCCT SONAME suffix), keeping `M.m`.
impl FromStr for ReaderVersion {
    type Err = ReaderVersionParseError;

    fn from_str(text: &str) -> Result<ReaderVersion, ReaderVersionParseError> {
        let error = || ReaderVersionParseError {
            input: text.to_string(),
        };
        let number = |part: &str| {
            if !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) {
                part.parse::<u32>().ok()
            } else {
                None
            }
        };
        let parts: Vec<Option<u32>> = text.split('.').map(number).collect();
        match parts.as_slice() {
            [Some(major), Some(minor), rest @ ..] if rest.iter().all(Option::is_some) => {
                Ok(ReaderVersion {
                    major: *major,
                    minor: *minor,
                })
            }
            _ => Err(error()),
        }
    }
}

impl Serialize for ReaderVersion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ReaderVersion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<ReaderVersion, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}
