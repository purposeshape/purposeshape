//! Clause 3 for the ranges a search is handed: the composed boxes the
//! solver's consumers read from a domain, beside its raw sides. For each
//! numeric auto, with `base` its base box (`DomainTable::default_boxes`),
//! every fitting point whose value lies inside `base` lies inside
//! `ParamDomain::clamp_box` under each `StrictBound` policy and inside
//! `seed_box` where it gives one, each compared by its two endpoints. A
//! point outside the base box is held to no composed range: whether a
//! search should reach it is the range setting's matter, not a bound's.
//!
//! Sound because each composed box is the sides with a missing one taken
//! from the base box, intersected with it (an open side kept, dropped, or
//! stepped one representable value inside, which a fitting value, never
//! equal to an open side, still meets), and falls back to the whole base
//! box where that is not a finite `lo < hi` box: so a fitting value inside
//! the base box and inside the raw sides lies inside every one.

use reify_constraints::{DomainTable, StrictBound};

use crate::fitting::{Point, numeric_autos};
use crate::part::Part;
use crate::reach::Reach;

const POLICIES: [StrictBound; 3] = [
    StrictBound::Kept,
    StrictBound::Dropped,
    StrictBound::SteppedInside,
];

/// Each fitting point inside an auto's base box that a composed range of
/// `table` cuts off, in the design's words; the pairs held counted.
pub fn held(
    part: &Part<'_>,
    table: &DomainTable,
    points: &[Point<'_>],
    reach: &mut Reach,
) -> Vec<String> {
    let bases = table.default_boxes();
    let mut broken = Vec::new();
    for auto in numeric_autos(part) {
        let Some(domain) = table.get(auto) else {
            continue;
        };
        let (base_lo, base_hi) = bases[auto];
        let ranges: Vec<(String, (f64, f64))> = POLICIES
            .iter()
            .map(|policy| (format!("clamp_box({policy:?})"), domain.clamp_box(*policy)))
            .chain(domain.seed_box().map(|seed| ("seed_box".to_owned(), seed)))
            .collect();
        let slot = part.design.unknowns[part.autos[auto]].slot;
        for point in points.iter().filter(|point| point.fits) {
            let Some(x) = point.numbers[auto] else {
                continue;
            };
            if !(base_lo <= x && x <= base_hi) {
                continue;
            }
            reach.held_to_composed += 1;
            reach.on_a_composed_edge +=
                usize::from(ranges.iter().any(|(_, (lo, hi))| x == *lo || x == *hi));
            for (range, (lo, hi)) in &ranges {
                if !(*lo <= x && x <= *hi) {
                    broken.push(format!(
                        "{}: `{slot}` = {x:e} ({:#018x}) lies outside {range} [{lo:e}, {hi:e}] \
                         ({:#018x}, {:#018x}), inside the base box [{base_lo:e}, {base_hi:e}]",
                        point.described(part),
                        x.to_bits(),
                        lo.to_bits(),
                        hi.to_bits()
                    ));
                }
            }
        }
    }
    broken
}
