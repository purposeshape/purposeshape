//! I11. A recursion equals its levels written out.
//!
//! **The two ways.** A definition whose guarded sub is of the definition
//! itself, `sub child = Node(n: n - 1) where n > 0`, and one hand-written
//! definition per level, `Node3` holding a `Node2` and so on down to
//! `Node0`, which has no child.
//!
//! **The map.** The same path on both sides, level by level, down to the
//! fourth instance: its parameter, its constraint, its plain sub, its
//! verdict on arguments, its summary, and whether its child is there. The
//! default roots are the same: the root alone.
//!
//! **Left out.** An instance read as a value, which names its definition.
//! The child of the last written level, which that level does not declare.
//!
//! **Varied.** The depth the root asks for, from none to three levels, and
//! a depth that is a root's parameter with no value, so the first guard is
//! undefined.
//!
//! **Out of reach.** A recursion with unknowns: what a solve across a
//! recursive instance decides is open in the solve design (the corpus entry
//! `unknowns/solve-across-recursive-instance-left-open` waits on it).

use crate::laws::Law;
use crate::pair::{Held, LeftOut, Pair};
use crate::program::Program;
use crate::reached::Reach;

pub const LAW: Law = Law {
    entry: "I11",
    name: "a recursion, or its levels written out",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Absent,
        Reach::Present,
        Reach::Satisfied,
        Reach::Violated,
        Reach::PresenceUndetermined,
        Reach::SummaryViolated,
    ],
};

/// The levels written out: `Node3` down to `Node0`.
const LEVELS: usize = 4;

const TAG: &str = "structure def Tag { param k : Int = 7 }\n";

/// What every level declares beside its child.
const LEVEL: &str = "param n : Int = 0   constraint n <= 1   sub tag : Tag";

fn pairs() -> Vec<Pair> {
    ["0", "1", "2", "3", "u"]
        .into_iter()
        .map(unfolded)
        .collect()
}

fn unfolded(depth: &str) -> Pair {
    let root = |node: &str| {
        format!("structure def Root {{ param u : Int   sub r = {node}(n: {depth}) }}\n")
    };
    let recursive = format!(
        "{TAG}structure def Node {{ {LEVEL}   sub child = Node(n: n - 1) where n > 0 }}\n{}",
        root("Node")
    );
    let mut written_out = format!("{TAG}structure def Node0 {{ {LEVEL} }}\n");
    for level in 1..LEVELS {
        written_out.push_str(&format!(
            "structure def Node{level} {{ {LEVEL}   sub child = Node{}(n: n - 1) where n > 0 }}\n",
            level - 1
        ));
    }
    written_out.push_str(&root(&format!("Node{}", LEVELS - 1)));

    let mut held = vec![
        Held::at("Root/summary"),
        Held::SameDefaultRoots {
            renamed: Vec::new(),
        },
    ];
    let mut instance = "Root.r".to_owned();
    for _ in 0..LEVELS {
        for below in [
            "",
            ".n",
            "/constraint[0]",
            ".tag.k",
            "/arguments",
            "/summary",
        ] {
            held.push(Held::at(&format!("{instance}{below}")));
        }
        instance.push_str(".child");
    }
    Pair {
        what: format!("a recursion asked for the depth {depth}, and its four levels written out"),
        left: Program::new(recursive, &["Root"]),
        right: Program::new(written_out, &["Root"]),
        held,
        left_out: LeftOut::nothing(),
    }
}
