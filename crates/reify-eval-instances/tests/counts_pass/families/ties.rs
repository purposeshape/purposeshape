//! What ties unknowns into one group: a term of an objective (specification
//! 2.6), with a sum split into its terms, a constant factor distributed
//! over a sum, and a product that is one term; a constraint shared
//! through a sub; a term of an objective inside an instance below that
//! the owner's unknown reaches only through the answer of that instance's
//! own solve (specification 2.2, "Used": "the answer of a solve below
//! included"); and a term of an objective written in a sub's braces, which
//! reads the instance that wrote them through `self` (#13156): two of the
//! owner's unknowns, which it ties; one instance down, a name of it times a member of another sub, each given from the
//! owner; and a member of another sub that is given two of the owner's
//! unknowns, of which it reads one.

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
        Design::new(
            "a product term in a sub's braces, of the writer's names",
            "Asm",
            "structure def Leaf { param t : Length = 1mm }\n\
             structure def Asm { let rail : Length = {rail}   let post : Length = {post}   \
             constraint rail >= 1mm   constraint post >= 1mm   \
             sub p : Leaf { minimize self.rail * self.post } }",
        )
        .unknown("rail", "Asm.rail", &VALUES)
        .unknown("post", "Asm.post", &VALUES),
        Design::new(
            "a product term in a sub's braces, of a writer's name and a sibling's member, one instance down",
            "Asm",
            "structure def Leaf { param t : Length = 1mm }\n\
             structure def Mid { param p : Length   param q : Length   sub leaf : Leaf { t = p }   \
             sub other : Leaf { minimize self.leaf.t * self.q } }\n\
             structure def Asm { let rail : Length = {rail}   let post : Length = {post}   \
             constraint rail >= 1mm   constraint post >= 1mm   sub m : Mid { p = rail   q = post } }",
        )
        .unknown("rail", "Asm.rail", &VALUES)
        .unknown("post", "Asm.post", &VALUES),
        Design::new(
            "a sibling's member read in a sub's braces, and another of it",
            "Asm",
            "structure def Leaf { param t : Length = 1mm   param v : Length = 1mm }\n\
             structure def Asm { let rail : Length = {rail}   let post : Length = {post}   \
             constraint rail >= 1mm   constraint post >= 1mm   sub leaf : Leaf { t = rail   v = post }   \
             sub p : Leaf { minimize self.leaf.v } }",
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
        Design::new(
            "a term in a sub's braces on the sub's own unknown, which another line of them ties to an argument",
            "Asm",
            "structure def Leaf { param t : Length = 1mm   param w : Length = auto }\n\
             structure def Asm { let n : Int = {n}   \
             sub a : Leaf { t = n * 10mm   constraint w >= 0mm   constraint w <= t   maximize w } }",
        )
        .unknown("n", "Asm.n", &[Int(3), Int(6)])
        .inner("Asm.a.w", &[Mm(20.0), Mm(30.0), Mm(40.0), Mm(50.0), Mm(60.0), Mm(70.0)]),
        Design::new(
            "a term of a sub's own on its unknown, which a term in its braces ties to a name of the writer",
            "Asm",
            "structure def Leaf { param w : Length = auto   constraint w >= 0mm   constraint w <= 70mm   maximize w }\n\
             structure def Asm { let n : Int = {n}   \
             sub a : Leaf { minimize abs(w - self.n * 10mm) } }",
        )
        .unknown("n", "Asm.n", &[Int(3), Int(6)])
        .inner("Asm.a.w", &[Mm(20.0), Mm(30.0), Mm(40.0), Mm(50.0), Mm(60.0), Mm(70.0)]),
    ]
}
