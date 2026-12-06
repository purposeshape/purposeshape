//! The identity table a generated module's header carries (D7, D8): which
//! Reify identifier names which product and which occurrence, and what
//! became of the identifiers a previous generation handed out.
//!
//! Plain data. The header codec writes and reads it; the generator and the
//! matcher build it.

use reify_ir::ProductRef;
use serde::{Deserialize, Serialize};

/// A product's name and 1-based dedupe index, as recorded in the header.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProductKey {
    pub name: String,
    pub dedupe: u32,
}

impl From<&ProductRef> for ProductKey {
    fn from(product: &ProductRef) -> ProductKey {
        ProductKey {
            name: product.name.clone(),
            dedupe: product.dedupe_index,
        }
    }
}

impl From<&ProductKey> for ProductRef {
    fn from(key: &ProductKey) -> ProductRef {
        ProductRef {
            name: key.name.clone(),
            dedupe_index: key.dedupe,
        }
    }
}

/// A product's structure identifier and its re-match bound (Q2): the
/// diagonal of its product-local bounding box, absent when it has no extent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProductRecord {
    pub structure: String,
    pub product: ProductKey,
    pub diagonal_mm: Option<f64>,
}

/// One occurrence: the identifier `id` of a component of product `product`
/// placed inside the assembly `scope`, at `at_mm` in the scope's frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OccurrenceRecord {
    pub scope: ProductKey,
    pub id: String,
    pub instance: String,
    pub product: ProductKey,
    pub at_mm: [f64; 3],
}

/// An identifier no longer in use. Retired identifiers are never handed out
/// again, so a stale reference fails loudly instead of binding elsewhere.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum RetiredRecord {
    Occurrence {
        scope: ProductKey,
        id: String,
        instance: String,
        product: ProductKey,
        retired_at: String,
    },
    Product {
        structure: String,
        product: ProductKey,
        retired_at: String,
    },
}

/// Why an occurrence kept its identifier on a match that deserves review.
/// Shared by the header's rematched record and the regeneration delta.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Rematch {
    /// Matched by nearest placement: the instance name changed or is empty.
    ByPlacement { distance_mm: f64 },
    /// Matched by instance name, but moved farther than the re-match bound.
    MovedBeyondBound { distance_mm: f64, bound_mm: f64 },
}

/// A kept identifier whose match needs review; lives until the next
/// regeneration (D8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RematchedRecord {
    pub scope: ProductKey,
    pub id: String,
    pub reason: Rematch,
    pub previous_instance: String,
    pub instance: String,
    pub previous_at_mm: [f64; 3],
    pub at_mm: [f64; 3],
    pub rematched_at: String,
}

/// A product left out of the module because it has no solids.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OmittedRecord {
    pub product: ProductKey,
}

/// Every identity record of one module, each kind in header order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IdentityTable {
    pub products: Vec<ProductRecord>,
    pub occurrences: Vec<OccurrenceRecord>,
    pub retired: Vec<RetiredRecord>,
    pub rematched: Vec<RematchedRecord>,
    pub omitted: Vec<OmittedRecord>,
}
