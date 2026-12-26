//! The orders that must not change an answer (C5): an order of candidates,
//! each list the reference is given in a permutation; and an order of
//! requests, paths asked before anything else is read.

use reify_core::InstancePath;

use crate::case::UnknownAt;
use crate::design::{Design, Literal};

/// A permutation of each list of a design: its unknowns' lists, then the
/// lists of the unknowns below, in the design's order.
#[derive(Debug, Clone)]
pub struct CandidateOrder {
    pub name: String,
    pub permutations: Vec<Vec<usize>>,
}

/// Paths asked first.
#[derive(Debug, Clone)]
pub struct RequestOrder {
    pub name: String,
    pub first: Vec<InstancePath>,
}

/// One order of candidates with one order of requests.
#[derive(Debug, Clone)]
pub struct Order {
    pub candidates: CandidateOrder,
    pub requests: RequestOrder,
}

impl Order {
    pub fn name(&self) -> String {
        format!(
            "candidates {}, requests {}",
            self.candidates.name, self.requests.name
        )
    }
}

impl CandidateOrder {
    /// `design` with each list in this order's permutation.
    pub fn applied(&self, design: &Design) -> Design {
        let mut design = design.clone();
        let lists = design
            .unknowns
            .iter_mut()
            .map(|unknown| &mut unknown.values)
            .chain(design.inner.iter_mut().map(|(_, values)| values));
        for (values, permutation) in lists.zip(&self.permutations) {
            *values = permuted(values, permutation);
        }
        design
    }
}

/// The gate's orders of candidates: as listed, every list reversed, every
/// list rotated by one, and every second list reversed (the first as
/// listed, the second reversed, ...), so that two unknowns are tried in
/// opposite orders.
fn gate_candidates(design: &Design) -> Vec<CandidateOrder> {
    let lengths = list_lengths(design);
    let each = |name: &str, of: fn(usize, usize) -> Vec<usize>| CandidateOrder {
        name: name.to_owned(),
        permutations: lengths
            .iter()
            .enumerate()
            .map(|(list, &len)| of(list, len))
            .collect(),
    };
    vec![
        each("as listed", |_, len| as_listed(len)),
        each("reversed", |_, len| reversed(len)),
        each("rotated by one", |_, len| {
            (0..len).map(|k| (k + 1) % len).collect()
        }),
        each("every second list reversed", |list, len| {
            if list % 2 == 1 {
                reversed(len)
            } else {
                as_listed(len)
            }
        }),
    ]
}

fn as_listed(len: usize) -> Vec<usize> {
    (0..len).collect()
}

fn reversed(len: usize) -> Vec<usize> {
    (0..len).rev().collect()
}

/// Every order of candidates: the product of every permutation of every
/// list.
fn every_candidates(design: &Design) -> Vec<CandidateOrder> {
    list_lengths(design)
        .iter()
        .fold(vec![Vec::new()], |partial, &len| {
            partial
                .iter()
                .flat_map(|prefix: &Vec<Vec<usize>>| {
                    permutations(len).into_iter().map(move |permutation| {
                        let mut next = prefix.clone();
                        next.push(permutation);
                        next
                    })
                })
                .collect()
        })
        .into_iter()
        .enumerate()
        .map(|(index, permutations)| CandidateOrder {
            name: format!("permutation {index} {permutations:?}"),
            permutations,
        })
        .collect()
}

/// The orders of requests: every unknown's decision node first, in each
/// permutation of the unknowns where there are at most three, else in each
/// rotation; the root's summary first; the first counting constraint
/// first.
pub fn requests(
    unknowns: &[UnknownAt],
    summary: &InstancePath,
    constraints: &[InstancePath],
) -> Vec<RequestOrder> {
    let orders = if unknowns.len() <= 3 {
        permutations(unknowns.len())
    } else {
        (0..unknowns.len())
            .map(|start| {
                (0..unknowns.len())
                    .map(|k| (k + start) % unknowns.len())
                    .collect()
            })
            .collect()
    };
    let mut requests: Vec<RequestOrder> = orders
        .into_iter()
        .map(|order| RequestOrder {
            name: format!(
                "decisions {}",
                order
                    .iter()
                    .map(|&k| unknowns[k].slot)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            first: order.iter().map(|&k| unknowns[k].decision_node()).collect(),
        })
        .collect();
    requests.push(RequestOrder {
        name: "the summary".to_owned(),
        first: vec![summary.clone()],
    });
    if let Some(constraint) = constraints.first() {
        requests.push(RequestOrder {
            name: format!("`{constraint}`"),
            first: vec![constraint.clone()],
        });
    }
    requests
}

/// The gate's orders: each gate order of candidates with the first order
/// of requests, and each further order of requests with the candidates as
/// listed.
pub fn gate(design: &Design, requests: &[RequestOrder]) -> Vec<Order> {
    summed(gate_candidates(design), requests)
}

/// Each of `candidates` with the first of `requests`, then each further
/// one of `requests` with the first of `candidates`.
fn summed(candidates: Vec<CandidateOrder>, requests: &[RequestOrder]) -> Vec<Order> {
    let with_first = candidates.iter().map(|candidates| Order {
        candidates: candidates.clone(),
        requests: requests[0].clone(),
    });
    let as_listed = requests[1..].iter().map(|requests| Order {
        candidates: candidates[0].clone(),
        requests: requests.clone(),
    });
    with_first.chain(as_listed).collect()
}

/// Every order of candidates with the first order of requests, and every
/// further order of requests with the candidates as listed: what the gate
/// runs for a case flagged for every order.
pub fn every_candidates_summed(design: &Design, requests: &[RequestOrder]) -> Vec<Order> {
    summed(every_candidates(design), requests)
}

/// The most orders of candidates the wider walk takes with every order of
/// requests.
const PRODUCT_UP_TO: usize = 120;

/// The most orders of candidates the wider walk takes at all; past it, the
/// gate's.
const EVERY_CANDIDATE_ORDER_UP_TO: usize = 1296;

/// Which of its three steps the wider walk's orders took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EveryStep {
    /// Every order of candidates with every order of requests.
    Product,
    /// Every order of candidates with the first order of requests, and
    /// every further order of requests with the candidates as listed.
    EveryCandidateOrder,
    /// The gate's orders.
    FellToGate,
}

/// The wider walk's orders: every order of candidates with every order of
/// requests where the lists have at most [`PRODUCT_UP_TO`] orders between
/// them; every order of candidates summed with every order of requests up
/// to [`EVERY_CANDIDATE_ORDER_UP_TO`]; else the gate's. The step taken is
/// returned so that a fallback is counted, never silent.
pub fn every(design: &Design, requests: &[RequestOrder]) -> (EveryStep, Vec<Order>) {
    let orders = list_lengths(design).iter().fold(1, |orders: usize, &len| {
        orders.saturating_mul(factorial(len))
    });
    if orders <= PRODUCT_UP_TO {
        let product = every_candidates(design)
            .into_iter()
            .flat_map(|candidates| {
                requests.iter().map(move |requests| Order {
                    candidates: candidates.clone(),
                    requests: requests.clone(),
                })
            })
            .collect();
        (EveryStep::Product, product)
    } else if orders <= EVERY_CANDIDATE_ORDER_UP_TO {
        (
            EveryStep::EveryCandidateOrder,
            every_candidates_summed(design, requests),
        )
    } else {
        (EveryStep::FellToGate, gate(design, requests))
    }
}

fn list_lengths(design: &Design) -> Vec<usize> {
    design
        .unknowns
        .iter()
        .map(|unknown| unknown.values.len())
        .chain(design.inner.iter().map(|(_, values)| values.len()))
        .collect()
}

fn factorial(len: usize) -> usize {
    (1..=len).fold(1, usize::saturating_mul)
}

fn permuted(values: &[Literal], permutation: &[usize]) -> Vec<Literal> {
    permutation.iter().map(|&k| values[k]).collect()
}

/// Every permutation of `0..len`, the identity first.
fn permutations(len: usize) -> Vec<Vec<usize>> {
    if len == 0 {
        return vec![Vec::new()];
    }
    permutations(len - 1)
        .into_iter()
        .flat_map(|shorter| {
            (0..len).rev().map(move |at| {
                let mut longer = shorter.clone();
                longer.insert(at, len - 1);
                longer
            })
        })
        .collect()
}
