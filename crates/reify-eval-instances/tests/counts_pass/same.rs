//! The same however written: two designs the rulings call equivalent give
//! the same relation, and so the same groups. Each pair writes one design
//! two ways; both are judged on their own (so each is covered by its
//! trials), and then compared through a map of paths: the constraints any
//! trial found, those counted for each unknown, and the groups.
//!
//! The ways, each the plan's 5.3 or a ruling: a sub and a structure value;
//! an inline constructor call and one wrapped in a named function (entry
//! `made-instances/inline-or-wrapped-constructor-same-answer`); an
//! expression in place and one named by a `let` first (Leo, 2026-12-08: a
//! `let` is transparent); members in another order (specification 2.6);
//! an argument a path from further out replaces, and none written, for the
//! instance that writes it and for the one above (Leo, 2026-12-15, "The
//! outermost line holds": what it replaces decides nothing there; #13149).
//! A pass that lists too much in one way only passes the cover duty and is
//! caught here.

use reify_core::InstancePath;

use crate::design::{Design, Literal::Mm};
use crate::judge::{Judged, judged};
use crate::program::path;

pub struct Pair {
    pub name: &'static str,
    pub left: Design,
    pub right: Design,
    /// Each left path at or below the first maps to the same steps below
    /// the second; the longest prefix that matches is used, once.
    pub map: Vec<(&'static str, &'static str)>,
}

impl Pair {
    fn mapped(&self, left: &InstancePath) -> InstancePath {
        let best = self
            .map
            .iter()
            .map(|(from, to)| (path(from), path(to)))
            .filter(|(from, _)| {
                from.root() == left.root() && left.steps().starts_with(from.steps())
            })
            .max_by_key(|(from, _)| from.steps().len());
        match best {
            None => left.clone(),
            Some((from, to)) => InstancePath::from_steps(
                to.root().clone(),
                to.steps()
                    .iter()
                    .chain(&left.steps()[from.steps().len()..])
                    .cloned()
                    .collect(),
            )
            .unwrap_or_else(|error| panic!("`{left}` maps to a path: {error}")),
        }
    }
}

/// What comparing one pair found: each side's own judgement, and each way
/// the two relations differ.
pub struct Compared {
    pub left: Judged,
    pub right: Judged,
    pub differing: Vec<String>,
}

pub fn compared(pair: &Pair) -> Compared {
    let left = judged(&pair.left);
    let right = judged(&pair.right);
    let mut differing = Vec::new();
    if left.fault.is_none() && right.fault.is_none() {
        let found: Vec<InstancePath> = left.constraints.iter().map(|c| pair.mapped(c)).collect();
        if !same_set(&found, &right.constraints) {
            differing.push(format!(
                "the map is wrong: the left's constraints map to {} and the right has {}",
                listed(&found),
                listed(&right.constraints)
            ));
        }
        for (index, unknown) in pair.left.unknowns.iter().enumerate() {
            let counted: Vec<InstancePath> =
                left.counted[index].iter().map(|c| pair.mapped(c)).collect();
            if !same_set(&counted, &right.counted[index]) {
                differing.push(format!(
                    "`{}` counts {} on the left and {} on the right",
                    unknown.slot,
                    listed(&counted),
                    listed(&right.counted[index])
                ));
            }
        }
        if !same_groups(&left.groups, &right.groups) {
            differing.push(format!(
                "the groups are {:?} on the left and {:?} on the right",
                left.groups, right.groups
            ));
        }
    }
    Compared {
        left,
        right,
        differing,
    }
}

fn same_set(left: &[InstancePath], right: &[InstancePath]) -> bool {
    left.iter().all(|path| right.contains(path)) && right.iter().all(|path| left.contains(path))
}

fn same_groups(left: &[Vec<usize>], right: &[Vec<usize>]) -> bool {
    let sorted = |groups: &[Vec<usize>]| {
        let mut groups: Vec<Vec<usize>> = groups
            .iter()
            .map(|group| {
                let mut group = group.clone();
                group.sort_unstable();
                group
            })
            .collect();
        groups.sort();
        groups
    };
    sorted(left) == sorted(right)
}

fn listed(paths: &[InstancePath]) -> String {
    let mut shown: Vec<String> = paths.iter().map(ToString::to_string).collect();
    shown.sort();
    format!("[{}]", shown.join(", "))
}

const PLATE: &str = "structure def Plate { param t : Length   param w : Length = 1mm   \
                     constraint t <= 30mm   constraint w >= 2mm }\n";

const VALUES: [crate::design::Literal; 2] = [Mm(10.0), Mm(40.0)];

/// A leaf that needs no argument, whose constraint `40mm` breaks.
const LEAF: &str = "structure def Leaf { param t : Length = 1mm   constraint t <= 30mm }\n";

/// `Mid`, whose leaf is given `inner` and handed a length by `Top`, which
/// owns nothing: the unknown is `Mid`'s.
fn replaced(name: &str, inner: &str) -> Design {
    Design::new(
        name,
        "Top",
        format!(
            "{LEAF}structure def Mid {{ let u : Length = {{u}}   constraint u >= 20mm   \
             constraint self.leaf.t <= 20mm   sub leaf : Leaf {inner} }}\n\
             structure def Top {{ sub m : Mid {{ leaf.t = 8mm }} }}"
        ),
    )
    .owned_by("Top.m")
    .unknown("u", "Top.m.u", &VALUES)
}

/// `Top`, whose `u` goes to a parameter of `Mid` that `inner` may read, and
/// whose `v` goes to the leaf by path.
fn replaced_below(name: &str, inner: &str) -> Design {
    Design::new(
        name,
        "Top",
        format!(
            "{LEAF}structure def Mid {{ param p : Length = 1mm   sub leaf : Leaf {inner} }}\n\
             structure def Top {{ let u : Length = {{u}}   let v : Length = {{v}}   constraint u \
             >= 20mm   sub m : Mid {{ p = self.u   leaf.t = self.v }} }}"
        ),
    )
    .unknown("u", "Top.u", &VALUES)
    .unknown("v", "Top.v", &VALUES)
}

fn asm(name: &str, text: String) -> Design {
    Design::new(name, "Asm", text).unknown("u", "Asm.u", &VALUES)
}

/// A `Beam` whose own unknown `k` a line ties to what it is given, written
/// in its body as `own` or in its braces as `braces`.
fn placed(name: &str, own: &str, braces: &str) -> Design {
    asm(
        name,
        format!(
            "structure def Beam {{ param len : Length   param k : Length = auto   \
             constraint k <= 30mm   {own}   minimize k }}\n\
             structure def Asm {{ let u : Length = {{u}}   sub a : Beam {{ len = u   {braces} }} }}"
        ),
    )
    .inner("Asm.a.k", &VALUES)
}

pub fn pairs() -> Vec<Pair> {
    vec![
        Pair {
            name: "a sub and a structure value",
            left: asm(
                "the sub",
                format!(
                    "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub d : Plate {{ t = u }}   \
                     constraint self.d.t <= 20mm   constraint self.d.w >= 2mm }}"
                ),
            ),
            right: asm(
                "the structure value",
                format!(
                    "{PLATE}structure def Asm {{ let u : Length = {{u}}   let d = Plate(t: u)   \
                     constraint d.t <= 20mm   constraint d.w >= 2mm }}"
                ),
            ),
            map: vec![("Asm.d", "Asm.d/made[0]")],
        },
        Pair {
            name: "an inline constructor call and a wrapped one",
            left: asm(
                "inline",
                format!(
                    "{PLATE}fn mk(v : Length) -> Plate {{ Plate(t: v) }}\n\
                     structure def Asm {{ let u : Length = {{u}}   let d = Plate(t: u)   \
                     constraint d.t <= 20mm   constraint d.w >= 2mm }}"
                ),
            ),
            right: asm(
                "wrapped",
                format!(
                    "{PLATE}fn mk(v : Length) -> Plate {{ Plate(t: v) }}\n\
                     structure def Asm {{ let u : Length = {{u}}   let d = mk(u)   \
                     constraint d.t <= 20mm   constraint d.w >= 2mm }}"
                ),
            ),
            map: vec![("Asm.d/made[0]", "Asm.d/made[0,0]")],
        },
        Pair {
            name: "an argument in place and named by a let",
            left: asm(
                "in place",
                format!(
                    "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub d : Plate {{ t = u * 2 }}   \
                     constraint self.d.w >= 2mm }}"
                ),
            ),
            right: asm(
                "named",
                format!(
                    "{PLATE}structure def Asm {{ let u : Length = {{u}}   let x = u * 2   sub d : Plate {{ t = x }}   \
                     constraint self.d.w >= 2mm }}"
                ),
            ),
            map: Vec::new(),
        },
        Pair {
            name: "a guard in place and named by a let",
            left: asm(
                "in place",
                "structure def Asm { param k : Length = 3mm   let u : Length = {u}   \
                 where u > 20mm { constraint k >= 4mm } }"
                    .to_owned(),
            ),
            right: asm(
                "named",
                "structure def Asm { param k : Length = 3mm   let u : Length = {u}   let big = u > 20mm   \
                 where big { constraint k >= 4mm } }"
                    .to_owned(),
            ),
            map: Vec::new(),
        },
        Pair {
            name: "an argument read by an owner's constraint, in place and through a let",
            left: asm(
                "in place",
                format!(
                    "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub d : Plate {{ t = u }}   \
                     constraint self.d.t + self.d.w <= 25mm }}"
                ),
            ),
            right: asm(
                "named",
                format!(
                    "{PLATE}structure def Asm {{ let u : Length = {{u}}   sub d : Plate {{ t = u }}   \
                     let s = self.d.t + self.d.w   constraint s <= 25mm }}"
                ),
            ),
            map: Vec::new(),
        },
        Pair {
            name: "members in another order",
            left: Design::new(
                "first order",
                "Asm",
                format!(
                    "{PLATE}structure def Asm {{ let u : Length = {{u}}   let v : Length = {{v}}   \
                     constraint u + v <= 45mm   sub d : Plate {{ t = v }}   constraint u >= 20mm }}"
                ),
            )
            .unknown("u", "Asm.u", &VALUES)
            .unknown("v", "Asm.v", &VALUES),
            right: Design::new(
                "second order",
                "Asm",
                format!(
                    "{PLATE}structure def Asm {{ constraint u >= 20mm   sub d : Plate {{ t = v }}   \
                     let v : Length = {{v}}   constraint u + v <= 45mm   let u : Length = {{u}} }}"
                ),
            )
            .unknown("u", "Asm.u", &VALUES)
            .unknown("v", "Asm.v", &VALUES),
            map: vec![
                ("Asm/constraint[0]", "Asm/constraint[1]"),
                ("Asm/constraint[1]", "Asm/constraint[0]"),
            ],
        },
        Pair {
            name: "an argument a path from further out replaces, and none written",
            left: replaced("replaced", "{ t = self.u }"),
            right: replaced("not written", ""),
            map: Vec::new(),
        },
        Pair {
            name: "an argument replaced and none written, one level up",
            left: replaced_below("replaced", "{ t = self.p }"),
            right: replaced_below("not written", ""),
            map: Vec::new(),
        },
        Pair {
            name: "a line of a sub's own and the same line in its braces",
            left: placed("its own", "constraint k >= len", ""),
            right: placed("in its braces", "", "constraint k >= len"),
            map: vec![("Asm.a/constraint[1]", "Asm.a/braces/constraint[0]")],
        },
    ]
}
