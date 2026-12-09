//! Identity across a regeneration (D8, Q1): which previous identifier each
//! current product and occurrence keeps, which previous identifiers retire
//! for good, and which fresh identifiers are handed out.
//!
//! Pure and deterministic: every order follows the inputs' order, and
//! nothing is formatted. A first generation is a regeneration from an empty
//! identity table.

use std::collections::HashSet;

use reify_ir::ProductRef;

use crate::delta::Change;
use crate::identity::{
    IdentityTable, OccurrenceRecord, ProductKey, Rematch, RematchedRecord, RetiredRecord,
};
use crate::names::{
    IdentifierAllocator, MODULE_RESERVED, occurrence_base, positional_base, product_base,
};

/// The structure identifiers of the emitted products, and the previous
/// structure identifiers no longer in use.
pub struct Structures {
    /// One per product, in the order given.
    pub ids: Vec<String>,
    pub retired: Vec<RetiredRecord>,
}

/// A product keeps its previous structure identifier by name and dedupe
/// index; every previous identifier not kept is retired, and fresh
/// identifiers avoid both.
pub fn structure_identifiers(
    products: &[&ProductRef],
    previous: &IdentityTable,
    regenerated_at: &str,
) -> Structures {
    let mut names = IdentifierAllocator::new(MODULE_RESERVED);
    for retired in &previous.retired {
        if let RetiredRecord::Product { structure, .. } = retired {
            names.reserve(structure);
        }
    }
    let kept: Vec<Option<String>> = products
        .iter()
        .map(|product| {
            let key = ProductKey::from(*product);
            previous
                .products
                .iter()
                .find(|record| record.product == key)
                .map(|record| record.structure.clone())
                .filter(|structure| names.claim(structure))
        })
        .collect();
    let kept_ids: HashSet<&str> = kept.iter().flatten().map(String::as_str).collect();
    let retired = previous
        .products
        .iter()
        .filter(|record| !kept_ids.contains(record.structure.as_str()))
        .map(|record| {
            names.reserve(&record.structure);
            RetiredRecord::Product {
                structure: record.structure.clone(),
                product: record.product.clone(),
                retired_at: regenerated_at.to_string(),
            }
        })
        .collect();
    let ids = products
        .iter()
        .zip(kept)
        .map(|(product, kept)| {
            kept.unwrap_or_else(|| names.allocate(&product_base(&product.name), "Product"))
        })
        .collect();
    Structures { ids, retired }
}

/// A current component of one scope, as matching sees it.
pub struct Candidate<'a> {
    pub product: &'a ProductRef,
    pub instance: &'a str,
    /// The placement's translation, rounded as the header records it.
    pub at_mm: [f64; 3],
    /// The product's re-match bound (Q2); 0 when it has no extent.
    pub bound_mm: f64,
}

/// One scope's occurrence identifiers and what became of its previous ones.
pub struct ScopeIdentity {
    /// One per candidate, in candidate order.
    pub ids: Vec<String>,
    /// One per candidate; `None` when kept unchanged.
    pub changes: Vec<Option<Change>>,
    pub rematched: Vec<RematchedRecord>,
    pub retired: Vec<RetiredRecord>,
}

/// Matches the candidates of the assembly `scope` against the scope's
/// previous occurrences, then allocates: the scope's retired identifiers
/// are reserved, every kept identifier is claimed, the previous identifiers
/// not kept are retired, and the newcomers get fresh identifiers in
/// candidate order.
pub fn scope_identity(
    scope: &ProductRef,
    candidates: &[Candidate<'_>],
    fixed_reserved: &[&str],
    previous: &IdentityTable,
    regenerated_at: &str,
) -> ScopeIdentity {
    let scope_key = ProductKey::from(scope);
    let rows: Vec<&OccurrenceRecord> = previous
        .occurrences
        .iter()
        .filter(|row| row.scope == scope_key)
        .collect();
    let mut names = IdentifierAllocator::new(fixed_reserved);
    for retired in &previous.retired {
        if let RetiredRecord::Occurrence { scope, id, .. } = retired
            && *scope == scope_key
        {
            names.reserve(id);
        }
    }
    let mut matches = match_scope(&rows, candidates);
    for matched in &mut matches {
        if let Match::Kept { row, .. } = *matched
            && !names.claim(&rows[row].id)
        {
            *matched = Match::New;
        }
    }
    let mut kept_rows = vec![false; rows.len()];
    for matched in &matches {
        if let Match::Kept { row, .. } = *matched {
            kept_rows[row] = true;
        }
    }
    let retired = rows
        .iter()
        .zip(&kept_rows)
        .filter(|(_, kept)| !**kept)
        .map(|(row, _)| {
            names.reserve(&row.id);
            retire_occurrence(row, regenerated_at)
        })
        .collect();

    let mut identity = ScopeIdentity {
        ids: Vec::with_capacity(candidates.len()),
        changes: Vec::with_capacity(candidates.len()),
        rematched: Vec::new(),
        retired,
    };
    for (candidate, matched) in candidates.iter().zip(matches) {
        let (id, change) = match matched {
            Match::New => (
                names.allocate(
                    &occurrence_base(candidate.instance),
                    &positional_base(&candidate.product.name),
                ),
                Some(Change::Added),
            ),
            Match::Kept { row, kept } => {
                let row = rows[row];
                let change = match kept {
                    Kept::Unchanged => None,
                    Kept::Moved { distance_mm } => Some(Change::Moved { distance_mm }),
                    Kept::Rematched(reason) => {
                        identity.rematched.push(RematchedRecord {
                            scope: scope_key.clone(),
                            id: row.id.clone(),
                            reason,
                            previous_instance: row.instance.clone(),
                            instance: candidate.instance.to_string(),
                            previous_at_mm: row.at_mm,
                            at_mm: candidate.at_mm,
                            rematched_at: regenerated_at.to_string(),
                        });
                        Some(Change::Rematched(reason))
                    }
                };
                (row.id.clone(), change)
            }
        };
        identity.ids.push(id);
        identity.changes.push(change);
    }
    identity
}

/// Retires every previous occurrence whose scope is no longer emitted.
pub fn vanished_scope_retirements(
    present_scopes: &[&ProductRef],
    previous: &IdentityTable,
    regenerated_at: &str,
) -> Vec<RetiredRecord> {
    let present: HashSet<ProductKey> = present_scopes
        .iter()
        .map(|scope| ProductKey::from(*scope))
        .collect();
    previous
        .occurrences
        .iter()
        .filter(|row| !present.contains(&row.scope))
        .map(|row| retire_occurrence(row, regenerated_at))
        .collect()
}

fn retire_occurrence(row: &OccurrenceRecord, regenerated_at: &str) -> RetiredRecord {
    RetiredRecord::Occurrence {
        scope: row.scope.clone(),
        id: row.id.clone(),
        instance: row.instance.clone(),
        product: row.product.clone(),
        retired_at: regenerated_at.to_string(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Match {
    New,
    /// Keeps the identifier of `rows[row]`.
    Kept {
        row: usize,
        kept: Kept,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kept {
    Unchanged,
    Moved { distance_mm: f64 },
    Rematched(Rematch),
}

/// The D8 rules over one scope, one match per candidate, in order:
/// 1. the nearest remaining row of the same product name and the same
///    non-empty instance name (ties → the earlier row); a move beyond the
///    bound is kept but rematched;
/// 2. for candidates still unmatched, the nearest remaining row of the same
///    product name (ties → the earlier row) within the bound, rematched by
///    placement unless it is the same instance in the same place.
fn match_scope(rows: &[&OccurrenceRecord], candidates: &[Candidate<'_>]) -> Vec<Match> {
    let mut taken = vec![false; rows.len()];
    let mut matches = vec![Match::New; candidates.len()];
    for (matched, candidate) in matches.iter_mut().zip(candidates) {
        if candidate.instance.is_empty() {
            continue;
        }
        let Some((row, distance_mm)) = nearest_remaining(rows, &taken, candidate, |row| {
            row.instance == candidate.instance
        }) else {
            continue;
        };
        taken[row] = true;
        let kept = if distance_mm > candidate.bound_mm {
            Kept::Rematched(Rematch::MovedBeyondBound {
                distance_mm,
                bound_mm: candidate.bound_mm,
            })
        } else if distance_mm > 0.0 {
            Kept::Moved { distance_mm }
        } else {
            Kept::Unchanged
        };
        *matched = Match::Kept { row, kept };
    }
    for (matched, candidate) in matches.iter_mut().zip(candidates) {
        if *matched != Match::New {
            continue;
        }
        let nearest = nearest_remaining(rows, &taken, candidate, |_| true);
        let Some((row, distance_mm)) = nearest.filter(|(_, d)| *d <= candidate.bound_mm) else {
            continue;
        };
        taken[row] = true;
        let kept = if distance_mm == 0.0 && rows[row].instance == candidate.instance {
            Kept::Unchanged
        } else {
            Kept::Rematched(Rematch::ByPlacement { distance_mm })
        };
        *matched = Match::Kept { row, kept };
    }
    matches
}

/// The row not yet taken, of the candidate's product name and satisfying
/// `also`, nearest the candidate (ties → the earlier row), with its distance.
fn nearest_remaining(
    rows: &[&OccurrenceRecord],
    taken: &[bool],
    candidate: &Candidate<'_>,
    also: impl Fn(&OccurrenceRecord) -> bool,
) -> Option<(usize, f64)> {
    (0..rows.len())
        .filter(|&row| {
            !taken[row] && rows[row].product.name == candidate.product.name && also(rows[row])
        })
        .map(|row| (row, distance_mm(rows[row].at_mm, candidate.at_mm)))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
}

fn distance_mm(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b) * (a - b))
        .sum::<f64>()
        .sqrt()
}
