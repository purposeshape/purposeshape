//! I1. Naming a structure value changes nothing.
//!
//! **The two ways.** A constructor call written as a sub's argument,
//! `sub d = Widget(p: Plate(t: T))`, and the same call named first,
//! `let c = Plate(t: T)` with `sub d = Widget(p: c)`. And a sub given
//! something by path, `sub m : Mid { leaf.t = G }`, read at its place, `let
//! r = self.m.leaf.t`, and through a name for its value, `let v = self.m`
//! with `let r = v.leaf.t` (#13178).
//!
//! **The map.** The same path on both sides, except for the instance the
//! call makes, which moves from below the parameter that receives it to
//! below the name: `Asm.d.p/made[0]` is `Asm.c/made[0]`.
//!
//! **Left out.** The receiving sub's own summary: what an argument's
//! expression makes is the writer's (Leo's ruling of 2026-12-01 on
//! catalogue question Q-I3), and it is counted where its path lies, so the
//! sub's summary changes while the root's does not. The class of an
//! undetermined verdict, which a read back out of a made value may turn
//! from partial to other (instances PRD D10(h)). Nothing, of the sub given
//! something by path.
//!
//! **Side condition.** The call is evaluated once. Named once and passed to
//! two subs it makes one instance where the inline form makes two, so only
//! the values are held there.
//!
//! **Varied.** The plate's thickness: meeting its constraint, breaking it,
//! a root's parameter with no value, the literal `undef`. Whether the
//! receiving definition reads the value back. The sub's call form and its
//! braces form. One family is the model the ruling was given on: the
//! receiving sub has an unknown of its own and the argument reads it, under
//! each list of candidates. Of what the sub is given by path: a length, a
//! root's parameter with no value, `undef` and a claim one listed value
//! fits, each under no braces guard, one that holds and one that is false;
//! and, under none, whether the part between also writes the leaf's
//! parameter. Under a guard over such a text the parameter is not built
//! (#10885), so that is no pair.

use reify_ir::Value;

use crate::laws::Law;
use crate::pair::{Added, Held, LeftOut, Pair};
use crate::program::{Program, mm, path};
use crate::reached::Reach;
use crate::said::values_said;

pub const LAW: Law = Law {
    entry: "I1",
    name: "naming a structure value",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Satisfied,
        Reach::Violated,
        Reach::Undetermined,
        Reach::SummaryViolated,
        Reach::SummaryUndetermined,
        Reach::Solved,
        Reach::LeftOutApplied,
    ],
};

fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for thickness in ["5mm", "1mm", "u", "undef"] {
        for read_back in [false, true] {
            for braces in [false, true] {
                pairs.push(named_once(thickness, read_back, braces));
            }
        }
        pairs.push(named_once_passed_twice(thickness));
    }
    pairs.extend(the_argument_reads_the_receivers_unknown());
    pairs.extend(a_sub_given_something_by_path());
    pairs
}

const PLATE: &str = "structure def Plate { param t : Length   constraint t >= 3mm }\n";

/// A sub of `Widget` given `argument`, in its braces form or its call form.
fn sub(name: &str, argument: &str, braces: bool) -> String {
    if braces {
        format!("    sub {name} : Widget {{ p = {argument} }}\n")
    } else {
        format!("    sub {name} = Widget(p: {argument})\n")
    }
}

fn program(widget_reads: &str, members: &str) -> Program {
    Program::new(
        format!(
            "{PLATE}structure def Widget {{ param p : Plate = Plate(t: 5mm){widget_reads} }}\n\
             structure def Asm {{\n    param u : Length\n{members}}}\n"
        ),
        &["Asm"],
    )
}

fn named_once(thickness: &str, read_back: bool, braces: bool) -> Pair {
    let call = format!("Plate(t: {thickness})");
    let widget_reads = if read_back {
        "   constraint p.t >= 2mm"
    } else {
        ""
    };
    let mut held: Vec<Held> = [
        "Asm.d.p",
        "Asm.d.p/open.t",
        "Asm.d/arguments",
        "Asm.d/as-value",
        "Asm/summary",
    ]
    .into_iter()
    .map(Held::at)
    .collect();
    if read_back {
        held.push(Held::at("Asm.d/constraint[0]"));
    }
    for below in ["", ".t", "/constraint[0]", "/arguments", "/summary"] {
        held.push(Held::between(
            &format!("Asm.d.p/made[0]{below}"),
            &format!("Asm.c/made[0]{below}"),
        ));
    }
    Pair {
        what: format!(
            "{call} given to a sub in its {} form{}, inline and named",
            if braces { "braces" } else { "call" },
            if read_back {
                ", read back by the receiving definition"
            } else {
                ""
            }
        ),
        left: program(widget_reads, &sub("d", &call, braces)),
        right: program(
            widget_reads,
            &format!("    let c = {call}\n{}", sub("d", "c", braces)),
        ),
        held,
        left_out: LeftOut::class(),
    }
}

/// The call written in two subs' arguments, and named once for both: one
/// made instance where the inline form makes two, so the values alone are
/// held.
fn named_once_passed_twice(thickness: &str) -> Pair {
    let call = format!("Plate(t: {thickness})");
    let two = |argument: &str| format!("{}{}", sub("d", argument, false), sub("e", argument, true));
    Pair {
        what: format!("{call} given to two subs, inline twice and named once"),
        left: program("", &two(&call)),
        right: program("", &format!("    let c = {call}\n{}", two("c"))),
        held: [
            "Asm.d.p",
            "Asm.e.p",
            "Asm.d.p/open.t",
            "Asm.e.p/open.t",
            "Asm.d/as-value",
        ]
        .into_iter()
        .map(Held::at)
        .collect(),
        left_out: LeftOut::class(),
    }
}

/// The model of the ruling on Q-I3. `Motor` decides its own `shaft_d` from
/// 4 mm to 5 mm, and is given a flange made from it, whose `d >= 5mm` only
/// checks, being the writer's. Named, the flange is made in the rig. Either
/// way the motor decides `shaft_d` within its own bounds alone. Where two
/// listed values fit them, the reference decides none (a real unknown that
/// differs across the values that fit), so the cell `f` the named form adds
/// reads a failure and fails, and the rig's summary counts it there (a
/// summary counts a cell the rewrite adds where it failed).
fn the_argument_reads_the_receivers_unknown() -> Vec<Pair> {
    let program = |rig: &str| {
        Program::new(
            format!(
                "structure def Flange {{ param d : Length   constraint d >= 5mm }}\n\
                 structure def Motor {{\n    param shaft_d : Length = auto\n    \
                 constraint shaft_d >= 4mm\n    constraint shaft_d <= 5mm\n    \
                 param mount : Flange\n}}\n\
                 structure def Rig {{ {rig} }}\n"
            ),
            &["Rig"],
        )
    };
    let lists: [&[Value]; 6] = [
        &[mm(4.5)],
        &[mm(5.0)],
        &[mm(4.5), mm(5.0)],
        &[mm(5.0), mm(4.5)],
        &[mm(3.0), mm(4.5)],
        &[mm(6.0), mm(3.0)],
    ];
    lists
        .into_iter()
        .map(|tried| Pair {
            what: format!(
                "a flange made from the receiving motor's own unknown, tried at {}, inline and \
                 named",
                values_said(tried)
            ),
            left: program("sub m : Motor { mount = Flange(d: shaft_d) }")
                .trying("Rig.m.shaft_d", tried),
            right: program("let f = Flange(d: self.m.shaft_d)   sub m : Motor { mount = f }")
                .trying("Rig.m.shaft_d", tried),
            held: vec![
                Held::at("Rig.m.shaft_d"),
                Held::at("Rig.m.mount"),
                Held::at("Rig.m/constraint[0]"),
                Held::at("Rig.m/constraint[1]"),
                Held::at("Rig/summary"),
                Held::between("Rig.m.mount/made[0].d", "Rig.f/made[0].d"),
                Held::between(
                    "Rig.m.mount/made[0]/constraint[0]",
                    "Rig.f/made[0]/constraint[0]",
                ),
            ],
            left_out: LeftOut {
                class: true,
                added: vec![Added::Cell(path("Rig.f"))],
            },
        })
        .collect()
}

/// The sub `m` of `Asm`, given something by path for the parameter of its
/// own sub `leaf`, which `Asm` and `m` each read: at the sub, and through a
/// name for its value.
fn a_sub_given_something_by_path() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for given in ["5mm", "self.u", "undef", "auto"] {
        for guard in [None, Some(true), Some(false)] {
            pairs.push(read_through_a_name(given, guard, ""));
        }
        pairs.push(read_through_a_name(given, None, " { t = 1mm }"));
    }
    pairs
}

/// `Asm`'s `m` given `given` by path, under a guard that is `guard` where it
/// has one, over what `Mid` writes for its leaf, `inner`.
fn read_through_a_name(given: &str, guard: Option<bool>, inner: &str) -> Pair {
    let under = match guard {
        Some(_) => " where self.g",
        None => "",
    };
    let program = |reads: &str| {
        let program = Program::new(
            format!(
                "structure def Leaf {{ param t : Length = 3mm }}\n\
                 structure def Mid {{ sub leaf : Leaf{inner}   pub let twice = self.leaf.t * 2 }}\n\
                 structure def Asm {{\n    param u : Length\n    param g : Bool = {}\n    \
                 sub m : Mid {{ leaf.t = {given}{under} }}\n{reads}}}\n",
                guard.unwrap_or(true)
            ),
            &["Asm"],
        );
        match given {
            "auto" => program.trying("Asm/auto[m.leaf.t]", &[mm(7.0)]),
            _ => program,
        }
    };
    Pair {
        what: format!(
            "a sub given `leaf.t = {given}{under}` by path{}{}, read at its place and through a \
             name",
            match guard {
                Some(holds) => format!(", its guard {holds}"),
                None => String::new(),
            },
            if inner.is_empty() {
                ""
            } else {
                ", over what the part between writes"
            }
        ),
        left: program("    let r = self.m.leaf.t\n    let s = self.m.twice\n"),
        right: program("    let v = self.m\n    let r = v.leaf.t\n    let s = v.twice\n"),
        held: ["Asm.r", "Asm.s", "Asm.m.leaf.t", "Asm.m/as-value"]
            .into_iter()
            .map(Held::at)
            .collect(),
        left_out: LeftOut::nothing(),
    }
}
