//! What ties unknowns into one group: a term of an objective (specification
//! 2.6), with a sum split into its terms, a constant factor distributed
//! over a sum, and a product that is one term; and a constraint shared
//! through a sub.

use crate::design::{Design, Literal::Mm};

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
    ]
}
