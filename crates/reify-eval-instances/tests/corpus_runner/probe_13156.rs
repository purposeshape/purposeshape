use reify_eval_instances::HostAnswer;
use reify_ir::Value;

use crate::ordered_answers::{answers, candidates, mm};
use crate::solving::solve_kinds;

const D: &str = "structure def LeafW { param t : Length = 1mm  param w : Length = 1mm }\n\
structure def LeafD { param t : Length = 1mm }\n\
structure def LeafA { param t : Length = 1mm  param w : Length = auto }\n\
structure def LeafB { param w : Length = auto  constraint w >= 7mm }\n\
structure def Beam { param len : Length  param k : Length = auto  constraint k >= 0mm  constraint k <= len  minimize k }\n\
structure def Follows { param t : Length = 1mm }\n";

fn show(answer: &HostAnswer) -> String {
    match answer {
        HostAnswer::Value(Value::Scalar { si_value, .. }) => format!("{:.3}mm", si_value * 1000.0),
        HostAnswer::Summary(s) => s
            .undecided
            .iter()
            .map(|u| format!("{:?} {}; ", u.at, format!("{:?}", u.reason).chars().take(150).collect::<String>()))
            .chain([format!("failed {:?}", s.failed.len())])
            .collect(),
        HostAnswer::Problem(p) => format!("groups {:?}", p.relation.groups.iter().map(|g| g.unknowns.iter().map(|u| format!("{:?}", u.typed())).collect::<Vec<_>>()).collect::<Vec<_>>()),
        other => format!("{other:?}").chars().take(300).collect(),
    }
}

fn probe(label: &str, written: &str, solved: &[(&str, &[f64])], asked: &[&str]) {
    let lists: Vec<(&str, Vec<Value>)> = solved
        .iter()
        .map(|(at, l)| (*at, l.iter().copied().map(mm).collect()))
        .collect();
    let lists: Vec<(&str, &[Value])> = lists.iter().map(|(a, l)| (*a, l.as_slice())).collect();
    let source = format!("{D}{written}\n");
    let run = |paths: &[&str]| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            answers(&source, "Top", &solve_kinds(), Some(&candidates(&lists)), paths)
        }))
    };
    let forward = run(asked);
    let rev: Vec<&str> = asked.iter().rev().copied().collect();
    let backward = run(&rev);
    let (Ok(forward), Ok(backward)) = (forward, backward) else {
        println!("== {label}: PANIC");
        return;
    };
    println!("== {label}");
    for (at, (f, b)) in asked.iter().zip(forward.iter().zip(backward.iter().rev())) {
        let (f, b) = (show(f), show(b));
        if f == b {
            println!("   {at} = {f}");
        } else {
            println!("   {at} = {f}  BUT REVERSE {b}");
        }
    }
}

const C: &[f64] = &[5.0, 6.0, 7.0, 8.0, 9.0];

#[test]
fn probe_all() {
    let mids: &[(&str, &str, &str)] = &[
        ("writer param", "param p : Length = 1mm  sub other : LeafW { w = self.x  maximize self.p * w }", "p"),
        ("sibling's t by name", "param p : Length = 1mm  sub leaf : LeafD { t = self.p }  sub other : LeafW { w = self.x  maximize self.leaf.t * w }", "p"),
        ("sibling's t by path", "sub leaf : LeafD  sub other : LeafW { w = self.x  maximize self.leaf.t * w }", "leaf.t"),
        ("through a let", "param p : Length = 1mm  let q = p + 0mm  sub other : LeafW { w = self.x  maximize self.q * w }", "p"),
        ("two down", "param p : Length = 1mm  sub h : Deep { p = self.p  w = self.x }", "p"),
        ("both via writer", "param p : Length = 1mm  sub other : LeafD { maximize self.p * self.x }", "p"),
        ("x in braces via writer, sub's t", "param p : Length = 1mm  sub other : LeafD { t = self.p  maximize t * self.x }", "p"),
        ("own body", "param p : Length = 1mm  maximize p * x", "p"),
        ("guarded objective", "param p : Length = 1mm  param on : Bool = true  sub other : LeafW { w = self.x  maximize self.p * w where self.on }", "p"),
        ("let in braces", "param p : Length = 1mm  sub other : LeafW { w = self.x  let q = self.p + 0mm  maximize q * w }", "p"),
        ("other's own unknown", "param p : Length = 1mm  sub other : LeafA { constraint w == self.x  maximize self.p * w }", "p"),
    ];
    for (label, mid, hop) in mids {
        let defs = format!(
            "structure def Deep {{ param p : Length = 1mm  param w : Length = 1mm  sub other : LeafW {{ w = self.w  maximize self.p * w }} }}\n\
             structure def Mid {{ param x : Length = auto  {mid} }}\n"
        );
        let claim = format!("Top/auto[m.{hop}]");
        let read = format!("Top.m.{hop}");
        let mut solved = vec![("Top.u", C), ("Top.m.x", C)];
        if label.contains("own unknown") { solved.push(("Top.m.other.w", C)); }
        probe(&format!("{label} / plain"),
            &format!("{defs}structure def Top {{ param u : Length = auto  constraint u <= 6mm  constraint self.m.x >= 8mm  sub m : Mid {{ {hop} = self.u }} }}"),
            &solved, &["Top.u", "Top.m.x", &read, "Top/summary"]);
        solved[0].0 = &claim;
        probe(&format!("{label} / claim"),
            &format!("{defs}structure def Top {{ sub m : Mid {{ {hop} = auto }}  constraint self.m.{hop} <= 6mm  constraint self.m.x >= 8mm }}"),
            &solved, &[&claim, "Top.m.x", &read, "Top/summary"]);
    }
    // Same owner
    probe("same owner u,x; braces objective self.u * w",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  param x : Length = auto  sub other : LeafW { w = self.x  maximize self.u * w } }",
        &[("Top.u", C), ("Top.x", C)], &["Top.u", "Top.x", "Top/summary"]);
    probe("same owner u,x; braces objective t * w",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  param x : Length = auto  sub other : LeafW { t = self.u  w = self.x  maximize t * w } }",
        &[("Top.u", C), ("Top.x", C)], &["Top.u", "Top.x", "Top/summary"]);
    probe("same owner u,x; own body objective",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  param x : Length = auto  maximize u * x }",
        &[("Top.u", C), ("Top.x", C)], &["Top.u", "Top.x", "Top/summary"]);
    probe("one owner u only via self",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  sub other : LeafW { maximize self.u } }",
        &[("Top.u", C)], &["Top.u", "Top/summary"]);
    probe("owner u with other's own unknown",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  sub other : LeafA { maximize self.u * w } }",
        &[("Top.u", C), ("Top.other.w", C)], &["Top.u", "Top.other.w", "Top/summary"]);
    // false cycle guard
    probe("no false cycle: p read by y's objective, given from x",
        "structure def Mid { param p : Length = 1mm  param x : Length = auto  constraint x >= 6mm  constraint x <= 8mm  param y : Length = auto  sub other : LeafW { w = self.x  t = self.y  maximize self.p * t } }\n\
         structure def Top { sub m : Mid { p = self.m.x } }",
        &[("Top.m.x", C), ("Top.m.y", C)], &["Top.m.x", "Top.m.y", "Top/summary"]);
    probe("no false cycle: own-body twin",
        "structure def Mid { param p : Length = 1mm  param x : Length = auto  constraint x >= 6mm  constraint x <= 8mm  param y : Length = auto  sub other : LeafW { w = self.x  t = self.y }  maximize p * y }\n\
         structure def Top { sub m : Mid { p = self.m.x } }",
        &[("Top.m.x", C), ("Top.m.y", C)], &["Top.m.x", "Top.m.y", "Top/summary"]);
    probe("no false cycle: constraint twin",
        "structure def Mid { param p : Length = 1mm  param x : Length = auto  constraint x >= 6mm  constraint x <= 8mm  param y : Length = auto  sub other : LeafW { w = self.x  t = self.y  constraint self.p <= t } }\n\
         structure def Top { sub m : Mid { p = self.m.x } }",
        &[("Top.m.x", C), ("Top.m.y", C)], &["Top.m.x", "Top.m.y", "Top/summary"]);
    // reads directly
    let k: &[f64] = &[0.0, 5.0];
    let u: &[f64] = &[5.0, 10.0, 55.0, 100.0, 105.0];
    probe("not directly: by name",
        "structure def FollowsM { param t : Length = 1mm  minimize t }\nstructure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  sub a : Beam { len = self.u }  sub f : FollowsM { t = self.a.k } }",
        &[("Top.u", u), ("Top.a.k", k)], &["Top.u", "Top/summary"]);
    probe("not directly: sub's param in braces",
        "structure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  sub a : Beam { len = self.u }  sub f : Follows { t = self.a.k  minimize t } }",
        &[("Top.u", u), ("Top.a.k", k)], &["Top.u", "Top/summary"]);
    probe("not directly: via self in braces",
        "structure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  sub a : Beam { len = self.u }  sub f : Follows { minimize self.a.k } }",
        &[("Top.u", u), ("Top.a.k", k)], &["Top.u", "Top/summary"]);
    probe("not directly: via self let in braces",
        "structure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  sub a : Beam { len = self.u }  let q = self.a.k + 1mm  sub f : Follows { minimize self.q } }",
        &[("Top.u", u), ("Top.a.k", k)], &["Top.u", "Top/summary"]);
    probe("directly: via self let in braces",
        "structure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  let q = self.u + 1mm  sub f : Follows { minimize self.q } }",
        &[("Top.u", u)], &["Top.u", "Top/summary"]);
    probe("directly: via self in braces",
        "structure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  sub f : Follows { minimize self.u } }",
        &[("Top.u", u)], &["Top.u", "Top/summary"]);
    probe("directly: x given by name",
        "structure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  sub f : Follows { t = self.u  minimize t } }",
        &[("Top.u", u)], &["Top.u", "Top/summary"]);
    probe("groups: difference through t and w",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  param x : Length = auto  constraint x >= 7mm  sub other : LeafW { t = self.u  w = self.x  minimize abs(t - w) } }",
        &[("Top.u", C), ("Top.x", C)], &["Top.u", "Top.x", "Top/problem", "Top/summary"]);
    probe("groups: difference through self",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  param x : Length = auto  constraint x >= 7mm  sub other : LeafD { minimize abs(self.u - self.x) } }",
        &[("Top.u", C), ("Top.x", C)], &["Top.u", "Top.x", "Top/problem", "Top/summary"]);
    probe("groups: own body twin",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  param x : Length = auto  constraint x >= 7mm  minimize abs(u - x) }",
        &[("Top.u", C), ("Top.x", C)], &["Top.u", "Top.x", "Top/problem", "Top/summary"]);
    probe("writer let reads other's own unknown, by name twin",
        "structure def LeafT { param t : Length = 1mm  param w : Length = auto  constraint w >= 7mm }\nstructure def Top { sub other : LeafT { t = self.other.w + 1mm  minimize t * w } }",
        &[("Top.other.w", C)], &["Top.other.w", "Top/summary"]);
    probe("keyed entry",
        "structure def Mid { param p : Length = 1mm  param x : Length = auto  sub xs : Keyed<LeafW> { \"a\" => { w = self.x  maximize self.p * w } } }\nstructure def Top { param u : Length = auto  constraint u <= 6mm  constraint self.m.x >= 8mm  sub m : Mid { p = self.u } }",
        &[("Top.u", C), ("Top.m.x", C)], &["Top.u", "Top.m.x", "Top/summary"]);
    probe("in a branch",
        "structure def Mid { param p : Length = 1mm  param on : Bool = true  param x : Length = auto  where on { sub other : LeafW { w = self.x  maximize self.p * w } } }\nstructure def Top { param u : Length = auto  constraint u <= 6mm  constraint self.m.x >= 8mm  sub m : Mid { p = self.u } }",
        &[("Top.u", C), ("Top.m.x", C)], &["Top.u", "Top.m.x", "Top/summary"]);
    probe("trait writer three owners",
        "structure def Mid { param p : Length = 1mm  sub other : LeafA { constraint w <= 9mm  constraint w >= 5mm  maximize self.p * w } }\nstructure def Top { param u : Length = auto  constraint u <= 6mm  sub m : Mid { p = self.u } }",
        &[("Top.u", C), ("Top.m.other.w", C)], &["Top.u", "Top.m.other.w", "Top/summary"]);
    probe("groups: lets, difference through t and w",
        "structure def Top { let u : Length = auto  constraint u <= 6mm  let x : Length = auto  constraint x >= 7mm  sub other : LeafW { t = self.u  w = self.x  minimize abs(t - w) } }",
        &[("Top.u", C), ("Top.x", C)], &["Top.u", "Top.x", "Top/problem", "Top/summary"]);
    probe("groups: lets, difference through self",
        "structure def Top { let u : Length = auto  constraint u <= 6mm  let x : Length = auto  constraint x >= 7mm  sub other : LeafD { minimize abs(self.u - self.x) } }",
        &[("Top.u", C), ("Top.x", C)], &["Top.u", "Top.x", "Top/problem", "Top/summary"]);
    probe("no false cycle: x's own objective in the braces p is given to",
        "structure def Mid { param p : Length = 1mm  param x : Length = auto  constraint x <= 7mm  sub other : LeafW { t = self.p  maximize self.x } }\n\
         structure def Top { sub m : Mid { p = self.m.x } }",
        &[("Top.m.x", C)], &["Top.m.x", "Top.m.other.t", "Top/summary"]);
    // The braces objective whose writer name reads the sub's own unknown.
    probe("writer let reads other's own unknown",
        "structure def Top { let q = self.other.w + 1mm  sub other : LeafB { minimize self.q * w } }",
        &[("Top.other.w", C)], &["Top.other.w", "Top/summary"]);
    probe("writer let reads other's own unknown, constraint twin",
        "structure def Top { let q = self.other.w + 1mm  sub other : LeafB { constraint w <= self.q  minimize w } }",
        &[("Top.other.w", C)], &["Top.other.w", "Top/summary"]);
}

#[test]
fn probe_sibling() {
    // The braces constraint reads a sibling's member.
    probe("S1 constraint, one owner",
        "structure def Top { param u : Length = auto  sub leaf : LeafD { t = self.u }  sub other : LeafD { constraint self.leaf.t <= 6mm }  maximize u }",
        &[("Top.u", C)], &["Top.u", "Top.other/braces/constraint[0]", "Top/summary"]);
    probe("S2 constraint, one instance down",
        "structure def Mid { param p : Length = 1mm  sub leaf : LeafD { t = self.p }  sub other : LeafD { constraint self.leaf.t <= 6mm } }\n\
         structure def Top { param u : Length = auto  sub m : Mid { p = self.u }  maximize u }",
        &[("Top.u", C)], &["Top.u", "Top.m.other/braces/constraint[0]", "Top/summary"]);
    probe("S2b constraint, one instance down, name not sub",
        "structure def Mid { param p : Length = 1mm  sub leaf : LeafD { t = self.p }  sub other : LeafD { constraint self.p <= 6mm } }\n\
         structure def Top { param u : Length = auto  sub m : Mid { p = self.u }  maximize u }",
        &[("Top.u", C)], &["Top.u", "Top.m.other/braces/constraint[0]", "Top/summary"]);
    probe("S3 constraint, one instance down, by path",
        "structure def Mid { sub leaf : LeafD  sub other : LeafD { constraint self.leaf.t <= 6mm } }\n\
         structure def Top { param u : Length = auto  sub m : Mid { leaf.t = self.u }  maximize u }",
        &[("Top.u", C)], &["Top.u", "Top.m.other/braces/constraint[0]", "Top/summary"]);
    probe("S4 constraint reads another member of the sibling, violated",
        "structure def Two { param t : Length = 1mm  param v : Length = 9mm }\nstructure def Top { param u : Length = auto  constraint u <= 8mm  sub leaf : Two { t = self.u }  sub other : LeafD { t = self.u  constraint self.leaf.v <= 6mm }  maximize u }",
        &[("Top.u", C)], &["Top.u", "Top.other/braces/constraint[0]", "Top/summary"]);
    probe("S5 both members",
        "structure def Two { param t : Length = 1mm  param v : Length = 9mm }\nstructure def Top { param u : Length = auto  sub leaf : Two { t = self.u }  sub other : LeafD { constraint self.leaf.t <= 7mm  constraint self.leaf.v <= 6mm }  maximize u }",
        &[("Top.u", C)], &["Top.u", "Top.other/braces/constraint[0]", "Top.other/braces/constraint[1]", "Top/summary"]);
    probe("S6 objective reads directly via sibling, flat",
        "structure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  sub leaf : LeafD { t = self.u }  sub f : Follows { minimize min(self.leaf.t, 10mm) } }",
        &[("Top.u", &[5.0, 10.0, 55.0, 100.0, 105.0])], &["Top.u", "Top/summary"]);
    probe("S6b objective reads directly via name, flat",
        "structure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  sub f : Follows { minimize min(self.u, 10mm) } }",
        &[("Top.u", &[5.0, 10.0, 55.0, 100.0, 105.0])], &["Top.u", "Top/summary"]);
    probe("S6c own body, flat",
        "structure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  minimize min(u, 10mm) }",
        &[("Top.u", &[5.0, 10.0, 55.0, 100.0, 105.0])], &["Top.u", "Top/summary"]);
    probe("S7 objective reads other member of a sibling",
        "structure def Two { param t : Length = 1mm  param v : Length = 9mm }\nstructure def Top { param u : Length = auto  constraint u >= 10mm  constraint u <= 100mm  param y : Length = auto  constraint y <= 7mm  sub leaf : Two { t = self.u  v = self.y }  sub f : LeafD { t = self.u  maximize self.leaf.v } }",
        &[("Top.u", &[5.0, 10.0, 55.0, 100.0, 105.0]), ("Top.y", C)], &["Top.u", "Top.y", "Top/summary"]);
    probe("S8 other's own unknown bound by sibling through braces constraint",
        "structure def LeafU { param w : Length = auto  constraint w <= 9mm }\nstructure def Top { param u : Length = auto  constraint u >= 5mm  sub leaf : LeafD { t = self.u }  sub other : LeafU { constraint w >= self.leaf.t + 1mm  minimize w }  maximize u }",
        &[("Top.u", &[5.0, 6.0, 7.0, 8.0, 9.0, 10.0]), ("Top.other.w", &[5.0, 6.0, 7.0, 8.0, 9.0, 10.0])], &["Top.u", "Top.other.w", "Top/summary"]);
    probe("S8b same by self.u",
        "structure def LeafU { param w : Length = auto  constraint w <= 9mm }\nstructure def Top { param u : Length = auto  constraint u >= 5mm  sub leaf : LeafD { t = self.u }  sub other : LeafU { constraint w >= self.u + 1mm  minimize w }  maximize u }",
        &[("Top.u", &[5.0, 6.0, 7.0, 8.0, 9.0, 10.0]), ("Top.other.w", &[5.0, 6.0, 7.0, 8.0, 9.0, 10.0])], &["Top.u", "Top.other.w", "Top/summary"]);
    probe("S10 keyed sibling",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  sub xs : Keyed<LeafD> { \"a\" => { t = self.u } \"b\" => { t = 3mm } }  sub other : LeafA { constraint w <= 9mm  maximize self.xs[\"a\"].t * w } }",
        &[("Top.u", C), ("Top.other.w", C)], &["Top.u", "Top.other.w", "Top/summary"]);
    probe("S11 nested sibling",
        "structure def In { param v : Length = 1mm  sub leaf : LeafD { t = self.v } }\nstructure def Top { param u : Length = auto  constraint u <= 6mm  sub n : In { v = self.u }  sub other : LeafA { constraint w <= 9mm  maximize self.n.leaf.t * w } }",
        &[("Top.u", C), ("Top.other.w", C)], &["Top.u", "Top.other.w", "Top/summary"]);
    probe("S12 guard of the objective reads the sibling",
        "structure def B { param on : Bool = true }\nstructure def Top { param u : Length = auto  constraint u <= 6mm  sub b : B { on = self.u > 5mm }  sub other : LeafD { maximize self.u where self.b.on } }",
        &[("Top.u", C)], &["Top.u", "Top/summary"]);
    probe("S9 other's own unknown under objective reading sibling",
        "structure def Top { param u : Length = auto  constraint u <= 6mm  sub leaf : LeafD { t = self.u }  sub other : LeafA { constraint w <= 9mm  maximize self.leaf.t * w } }",
        &[("Top.u", C), ("Top.other.w", C)], &["Top.u", "Top.other.w", "Top/summary"]);
}

#[test]
fn zprobe_more() {
    let u: &[f64] = C;
    for (l, o) in [("own body, guard sibling", "maximize u where self.b.on"), ("own body, guard self", "maximize u where u > 5mm"),
        ("braces, guard sibling", "sub other : LeafD { maximize self.u where self.b.on }"),
        ("braces, guard self", "sub other : LeafD { maximize self.u where self.u > 5mm }"),
        ("braces param, guard param", "sub other : LeafD { t = self.u  maximize t where t > 5mm }")] {
        probe(l, &format!("structure def B {{ param on : Bool = true }}\nstructure def Top {{ param u : Length = auto  constraint u <= 6mm  sub b : B {{ on = self.u > 5mm }}  {o} }}"),
            &[("Top.u", u)], &["Top.u", "Top/summary"]);
    }
    let w: &[f64] = &[5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
    probe("child's unknown tied by a braces constraint to an argument",
        "structure def LeafU { param t : Length = 1mm  param w : Length = auto  constraint w <= 9mm }\nstructure def Top { param u : Length = auto  constraint u >= 5mm  sub other : LeafU { t = self.u  constraint w >= t + 1mm  minimize w }  maximize u }",
        &[("Top.u", w), ("Top.other.w", w)], &["Top.u", "Top.other.w", "Top/summary"]);
    probe("child's unknown tied by its own constraint to an argument",
        "structure def LeafU { param t : Length = 1mm  param w : Length = auto  constraint w <= 9mm constraint w >= t + 1mm  minimize w }\nstructure def Top { param u : Length = auto  constraint u >= 5mm  sub other : LeafU { t = self.u }  maximize u }",
        &[("Top.u", w), ("Top.other.w", w)], &["Top.u", "Top.other.w", "Top/summary"]);
    probe("other's own unknown, equality to an argument",
        "structure def Top { param u : Length = auto  constraint u >= 8mm  sub other : LeafA { t = self.u  constraint w == t  maximize w } }",
        &[("Top.u", w), ("Top.other.w", w)], &["Top.u", "Top.other.w", "Top/summary"]);
}
