//! What ties unknowns into one group: a term of an objective (specification
//! 2.6), with a sum split into its terms, a constant factor distributed
//! over a sum, and a product that is one term; a constraint shared
//! through a sub; and a term of an objective inside an instance below that
//! the owner's unknown reaches only through the answer of that instance's
//! own solve (specification 2.2, "Used": "the answer of a solve below
//! included").

use crate::design::{Design, Literal::Int, Literal::Mm};

const VALUES: [crate::design::Literal; 2] = [Mm(5.0), Mm(10.0)];

fn pair(name: &str, line: &'static str, terms: &[&'static str]) -> Design {
    Design::new(
        name,
        "Asm",
        "structure def Asm { let rail : Length = {rail}   let post : Length = {post}   \
         constraint rail >= 1mm   constraint post >= 1mm   {goal} }",
    )
    .unknown("rail", "Asm.rail", &VALUES)
    .unknown("post", "Asm.post", &VALUES)
    .goal(line, terms)
}

pub fn designs() -> Vec<Design> {
    vec![
        pair("a sum is two terms", "minimize rail + post", &["rail", "post"]),
        pair(
            "a constant factor over a sum",
            "minimize 2 * (rail + post)",
            &["2 * rail", "2 * post"],
        ),
        pair("a product is one term", "minimize rail * post", &["rail * post"]),
        Design::new(
            "a term through a let",
            "Asm",
            "structure def Asm { let rail : Length = {rail}   let post : Length = {post}   let both = rail * post   \
             constraint rail >= 1mm   constraint post >= 1mm   {goal} }",
        )
        .unknown("rail", "Asm.rail", &VALUES)
        .unknown("post", "Asm.post", &VALUES)
        .goal("minimize both", &["both"]),
        Design::new(
            "a product term inside an instance below",
            "Asm",
            "structure def Pair { param a : Length   param b : Length   minimize a * b }\n\
             structure def Asm { let rail : Length = {rail}   let post : Length = {post}   \
             constraint rail >= 1mm   constraint post >= 1mm   sub p : Pair { a = rail   b = post } }",
        )
        .unknown("rail", "Asm.rail", &VALUES)
        .unknown("post", "Asm.post", &VALUES),
        // `k`'s answer is 0 mm at n = 3 and 20 mm at n = 6, so the term
        // varies. An `Int` owner keeps the design off the default's
        // stretch questions in solve_answers' `shared` family, which walks
        // it too; the inner list holds a fitting `k` for every n of the
        // widened list, 2 to 7.
        Design::new(
            "a term inside an instance below, reached only through its inner solve's answer",
            "Asm",
            "structure def Beam { param len : Length   param k : Length = auto   \
             constraint k >= 0mm   constraint k >= len - 40mm   constraint k <= len   minimize k }\n\
             structure def Asm { let n : Int = {n}   sub a : Beam { len = n * 10mm } }",
        )
        .unknown("n", "Asm.n", &[Int(3), Int(6)])
        .inner("Asm.a.k", &[Mm(0.0), Mm(20.0), Mm(40.0), Mm(60.0)]),
    ]
}
