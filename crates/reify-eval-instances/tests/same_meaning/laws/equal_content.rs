//! C2. Equal content gives an equal thing.
//!
//! **The two ways.** A structure value made by one constructor call,
//! `let v = Peg(w: 12mm, h: 7mm)`, and a value of equal content reached
//! another way: the arguments in another order, an argument computed, a
//! default left out, the call wrapped in a function, a sub read as a value.
//!
//! **The map.** The same path on both sides: the value, a field read out of
//! it, how many members a set of it and a third value of that content has,
//! a list holding it, and a member of the value opened. (`==` does not
//! compare two structure values: the second output refuses it.)
//!
//! Where both ways are calls, the instance each makes too: `Top.v/made[0]`,
//! or `Top.v/made[0,0]` for the call inside the function.
//!
//! **Left out.** The root's summary, and for a sub read as a value the
//! instance made: it makes none, a call makes one.
//!
//! **Varied.** The way the value is reached, and whether the value's
//! definition has a constraint its content breaks.
//!
//! **Out of reach.** A result that is not deterministic, whose content is
//! the key it was made under and a nonce: the instance kinds have none yet,
//! and the core's own tests cover it
//! (`crates/reify-eval-core/tests/eval_core/determinism.rs`).

use crate::laws::Law;
use crate::pair::{Held, LeftOut, Pair};
use crate::program::Program;
use crate::reached::Reach;

pub const LAW: Law = Law {
    entry: "C2",
    name: "a value of equal content made another way",
    pairs,
    must_reach: &[Reach::Defined, Reach::SummaryViolated],
};

/// The value most ways reach, neither argument its parameter's default.
const VALUE: &str = "Peg(w: 12mm, h: 7mm)";

/// A value whose `h` is the default, for the way that leaves it out.
const WITH_A_DEFAULT: &str = "Peg(w: 12mm, h: 5mm)";

/// One way to a value: the call it is compared with, how it is written, and
/// the chain of the instance it makes below `Top.v`, where it makes one.
struct Way {
    of: &'static str,
    written: &'static str,
    made: Option<&'static str>,
}

/// `peg` is a function, and `a` and `b` are subs, the first in the braces
/// form and the second in the call form.
const WAYS: [Way; 6] = [
    Way {
        of: VALUE,
        written: "Peg(h: 7mm, w: 12mm)",
        made: Some("0"),
    },
    Way {
        of: VALUE,
        written: "Peg(w: 6mm * 2, h: 7mm)",
        made: Some("0"),
    },
    Way {
        of: WITH_A_DEFAULT,
        written: "Peg(w: 12mm)",
        made: Some("0"),
    },
    Way {
        of: VALUE,
        written: "peg()",
        made: Some("0,0"),
    },
    Way {
        of: VALUE,
        written: "self.a",
        made: None,
    },
    Way {
        of: VALUE,
        written: "self.b",
        made: None,
    },
];

fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for constraint in ["", "   constraint w >= 20mm"] {
        for way in &WAYS {
            let mut held: Vec<Held> = [
                "Top.v",
                "Top.area",
                "Top.members",
                "Top.listed",
                "Top.v/open.area",
            ]
            .into_iter()
            .map(Held::at)
            .collect();
            for below in way
                .made
                .iter()
                .flat_map(|_| [".w", ".h", ".area", "/summary"])
            {
                held.push(Held::between(
                    &format!("Top.v/made[0]{below}"),
                    &format!("Top.v/made[{}]{below}", way.made.unwrap_or_default()),
                ));
            }
            pairs.push(Pair {
                what: format!(
                    "`{}` and `{}`, where Peg holds `{}`",
                    way.of,
                    way.written,
                    constraint.trim()
                ),
                left: program(constraint, way.of, way.of),
                right: program(constraint, way.written, way.of),
                held,
                left_out: LeftOut::nothing(),
            });
        }
    }
    pairs
}

/// The program whose `v` is `written`, beside a set and a list holding it
/// and the call `of`.
fn program(constraint: &str, written: &str, of: &str) -> Program {
    Program::new(
        format!(
            "structure def Peg {{ param w : Length = 10mm   param h : Length = 5mm   \
             pub let area = w * h{constraint} }}\n\
             fn peg() -> Peg {{ {VALUE} }}\n\
             structure def Top {{\n    sub a : Peg {{ w = 12mm   h = 7mm }}\n    \
             sub b = Peg(h: 7mm, w: 12mm)\n    let v = {written}\n    let area = v.area\n    \
             let members = set{{v, {of}}}.count\n    let listed = [v, {of}]\n}}\n"
        ),
        &["Top"],
    )
}
