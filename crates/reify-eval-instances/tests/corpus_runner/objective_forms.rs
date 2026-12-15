//! The forms of a solve's objectives that an `[[expect]]` row pins
//! (docs/prds/solve-on-the-core.md sections 5.7, 5.8 and 5.11): what a
//! solve's ranks record (`ranks`, at `<root>/solves`: for one part, each
//! rank's terms and what the rank did) and the hint a violated or
//! undetermined constraint's report carries (`hint`: each unknown it reads
//! directly that is decided below, with the line that would claim it), as
//! against what a solve reads from `problem` (relation_forms.rs). The
//! objective lines are shared with a decision's `conflict`
//! (decision_form.rs).

use reify_core::InstancePath;
use serde::Deserialize;

/// One objective line, by the instance that writes it and its source text:
/// a term of a rank, or an objective a conflict names.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectiveLine {
    #[serde(deserialize_with = "crate::path_text::path")]
    pub writer: InstancePath,
    pub line: String,
}

/// A part's ranks: the unknowns of the part, and its ranks in order, each
/// with its terms and what it did. Written
/// `ranks = { part = [...], ranks = [{ did, terms = [...] }, ...] }`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "RawPartRanks")]
pub struct PartRanks {
    pub part: Vec<InstancePath>,
    pub ranks: Vec<Rank>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rank {
    pub terms: Vec<RankTerm>,
    pub did: RankOutcome,
}

/// What a rank did among the candidates the earlier ranks left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RankOutcome {
    /// It left fewer candidates than it was given.
    Narrowed,
    /// Every candidate it was given gives it the same value.
    Flat,
    /// An earlier rank left one candidate, or none could be compared.
    NotReached,
    /// Its objectives conflict.
    Conflict,
    /// Its term is undetermined.
    Undetermined,
}

/// One term of a rank: the objective line, the instance that writes it,
/// its sense, and where the line is written in braces, the sub whose braces
/// hold it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RankTerm {
    #[serde(deserialize_with = "crate::path_text::path")]
    pub writer: InstancePath,
    pub line: String,
    pub sense: Sense,
    #[serde(default, deserialize_with = "crate::path_text::optional_path")]
    pub in_braces_of: Option<InstancePath>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sense {
    Minimize,
    Maximize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPartRanks {
    #[serde(deserialize_with = "crate::path_text::paths")]
    part: Vec<InstancePath>,
    ranks: Vec<Rank>,
}

impl TryFrom<RawPartRanks> for PartRanks {
    type Error = String;

    fn try_from(raw: RawPartRanks) -> Result<Self, String> {
        if raw.part.is_empty() {
            return Err("`ranks.part` lists no unknown".to_string());
        }
        if raw.ranks.is_empty() {
            return Err("`ranks.ranks` lists no rank; a part with no rank pins none".to_string());
        }
        if let Some(at) = raw.ranks.iter().position(|rank| rank.terms.is_empty()) {
            return Err(format!("rank {at} of `ranks.ranks` lists no term"));
        }
        Ok(PartRanks {
            part: raw.part,
            ranks: raw.ranks,
        })
    }
}

/// One unknown a violated or undetermined constraint reads directly that
/// is decided below: the unknown, the definition that decides it where the
/// row names it, and the line that would claim it. A hint of no item is a
/// report that carries none.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HintItem {
    #[serde(deserialize_with = "crate::path_text::path")]
    pub unknown: InstancePath,
    pub decided_in: Option<String>,
    pub claim_line: String,
}
