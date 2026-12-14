//! SCRATCH (pre-2 of task 11994): never committed.

use crate::asked::asked;
use crate::program::{Program, mm, path};
use crate::said::said;
use reify_ir::Value;

fn show(name: &str, program: Program, paths: &[&str]) {
    println!("==== {name}");
    let compiled = match program.compiled() {
        Ok(c) => c,
        Err(why) => {
            println!("  NOT COMPILED: {why}");
            return;
        }
    };
    let paths: Vec<_> = paths.iter().map(|p| path(p)).collect();
    match asked(&compiled, paths.iter()) {
        Ok(run) => {
            for p in &paths {
                println!("  {p} = {}", said(run.at(p)));
            }
            println!("  solves = {}", run.solves());
        }
        Err(why) => println!("  CORE: {why}"),
    }
}

const PAIR: &str = "structure def Pair { param b : Length = auto   constraint b >= 2mm   constraint b <= 4mm   pub let w = b * 2 }\n";

fn l3() -> Vec<Value> {
    vec![mm(1.0), mm(3.0), mm(5.0)]
}

#[test]
fn scratch_variant() {
    for (name, purposes) in [("left", "    purpose fine(self)\n"), ("right", "    purpose robust(self)\n    purpose fine(self)\n")] {
        show(
            name,
            Program::new(
                format!("purpose fine(subject : Structure) {{ constraint subject.b >= 1mm }}\npurpose robust(subject : Structure) {{ constraint subject.b >= 5mm }}\nstructure def Pair {{\n    param b : Length = auto\n    constraint b >= 2mm\n    constraint b <= 4mm\n{purposes}}}\nstructure def Asm {{ sub i : Pair }}\n"),
                &["Asm"],
            )
            .trying("Asm.i.b", &[mm(5.0), mm(3.0)]),
            &["Asm.i.b", "Asm.i/summary", "Asm/summary"],
        );
    }
}

fn runs(text: String, paths: &[&str]) -> Vec<(&'static str, u64)> {
    let compiled = Program::new(text, &["Asm"]).trying("Asm.n", &[Value::Int(5), Value::Int(3)]).compiled().expect("compiles");
    let paths: Vec<_> = paths.iter().map(|p| path(p)).collect();
    let run = asked(&compiled, paths.iter()).expect("quiet");
    for p in &paths {
        print!("  {p}={};", said(run.at(p)));
    }
    println!();
    run.body_runs.by_kind().filter(|(_, n)| *n > 0).collect()
}

#[test]
fn scratch_i14() {
    let program = |member: &str| format!("structure def Tag {{ param k : Int = 7 }}\nstructure def Gear {{ param k : Int = 9   constraint k >= 0 }}\nstructure def Asm {{\n    param on : Bool = true\n    param off : Bool = false\n    param ub : Bool\n    let rc : Bool = not rd\n    let rd : Bool = not rc\n    param n : Int = auto\n    constraint n >= 2\n    constraint n <= 4\n    let only = 1\n    where off {{\n        {member}\n    }}\n    let r = n * 2\n}}\n");
    let paths = ["Asm.n", "Asm/constraint[0]", "Asm/constraint[1]", "Asm.r", "Asm.rc", "Asm/guard[0]", "Asm/guard[1]", "Asm.s", "Asm.x", "Asm/constraint[2]", "Asm/summary"];
    let members = ["let x = 1", "let x = n + 1", "let x = only + 1", "sub s : Tag", "sub s : Gear", "let s = 7", "constraint n >= 5", "constraint n <= 4", "let x = 1 where on", "let x = 1 where rc", "let x = 1 where ub"];
    let mut all = Vec::new();
    for m in members {
        println!("== {m}");
        let r = runs(program(m), &paths);
        println!("  {r:?}");
        all.push((m, r));
    }
}

#[test]
fn scratch_print() {
    // I12 sub
    show(
        "I12 sub + container constraint",
        Program::new(
            format!("{PAIR}structure def Asm {{ sub i : Pair   constraint self.i.b >= 5mm }}\n"),
            &["Asm"],
        )
        .trying("Asm.i.b", &l3()),
        &["Asm.i.b", "Asm.i.w", "Asm.i/constraint[0]", "Asm.i/summary", "Asm/constraint[0]", "Asm/summary", "Asm.i/problem"],
    );
    show(
        "I12 list element + container constraint",
        Program::new(
            format!("{PAIR}structure def Asm {{ sub xs : List<Pair>   constraint xs.count == 1   constraint self.xs[0].b >= 5mm }}\n"),
            &["Asm"],
        )
        .trying("Asm.xs[0].b", &l3()),
        &["Asm.xs[0].b", "Asm.xs[0].w", "Asm.xs[0]/summary", "Asm/constraint[0]", "Asm/summary"],
    );
    show(
        "I12 keyed element + container constraint",
        Program::new(
            format!("{PAIR}structure def Asm {{ sub xs : Keyed<Pair> {{ \"a\" => {{ }} }}   constraint self.xs[\"a\"].b >= 5mm }}\n"),
            &["Asm"],
        )
        .trying("Asm.xs[\"a\"].b", &l3()),
        &["Asm.xs[\"a\"].b", "Asm.xs[\"a\"]/summary", "Asm/constraint[0]", "Asm/summary"],
    );
    show(
        "I12 made + container constraint",
        Program::new(
            format!("{PAIR}structure def Asm {{ let p = Pair()   constraint p.b >= 5mm }}\n"),
            &["Asm"],
        )
        .trying("Asm.p/made[0].b", &l3()),
        &["Asm.p/made[0].b", "Asm.p/made[0].w", "Asm.p/made[0]/constraint[0]", "Asm.p/made[0]/summary", "Asm.p/open.b", "Asm.p/open.w", "Asm.p", "Asm/constraint[0]", "Asm/summary"],
    );
    show(
        "I12 sibling",
        Program::new(
            format!("{PAIR}structure def Check {{ param x : Length   constraint x >= 5mm }}\nstructure def Asm {{ sub i : Pair   sub j : Check {{ x = self.i.b }} }}\n"),
            &["Asm"],
        )
        .trying("Asm.i.b", &l3()),
        &["Asm.i.b", "Asm.j/constraint[0]", "Asm.j/summary", "Asm/summary"],
    );
    show(
        "I12 purpose on sub",
        Program::new(
            format!("{PAIR}purpose robust(subject : Structure) {{ constraint subject.b >= 5mm }}\nstructure def Asm {{ sub i : Pair   purpose robust(self.i) }}\n"),
            &["Asm"],
        )
        .trying("Asm.i.b", &l3()),
        &["Asm.i.b", "Asm/purpose[0]", "Asm/purpose[0]/constraint[0]", "Asm/purpose[0]/summary", "Asm/summary"],
    );
    show(
        "I12 purpose on list element",
        Program::new(
            format!("{PAIR}purpose robust(subject : Structure) {{ constraint subject.b >= 5mm }}\nstructure def Asm {{ sub xs : List<Pair>   constraint xs.count == 1   purpose robust(self.xs[0]) }}\n"),
            &["Asm"],
        )
        .trying("Asm.xs[0].b", &l3()),
        &["Asm.xs[0].b", "Asm/purpose[0]/constraint[0]", "Asm/purpose[0]/summary", "Asm/summary"],
    );
    // I13
    for guard in ["", " where on", " where off", " where ub"] {
        show(
            &format!("I13 purpose in root over sub{guard}"),
            Program::new(
                format!("{PAIR}purpose robust(subject : Structure) {{ constraint subject.b >= 5mm }}\npurpose fine(subject : Structure) {{ constraint subject.b >= 1mm }}\nstructure def Asm {{ param on : Bool = true   param off : Bool = false   param ub : Bool   sub i : Pair   purpose robust(self.i){guard}   purpose fine(self.i) }}\n"),
                &["Asm"],
            )
            .trying("Asm.i.b", &l3()),
            &["Asm.i.b", "Asm/purpose[0]", "Asm/purpose[0]/constraint[0]", "Asm/purpose[0]/summary", "Asm/purpose[1]/constraint[0]", "Asm/summary"],
        );
    }
    show(
        "I13 purpose on self (owner)",
        Program::new(
            "purpose robust(subject : Structure) { constraint subject.b >= 5mm }\nstructure def Asm { param b : Length = auto   constraint b >= 2mm   constraint b <= 4mm   purpose robust(self) }\n",
            &["Asm"],
        )
        .trying("Asm.b", &l3()),
        &["Asm.b", "Asm/purpose[0]/constraint[0]", "Asm/purpose[0]/summary", "Asm/summary", "Asm/problem"],
    );
    show(
        "I13 purpose in a sub's def applying to its own sub",
        Program::new(
            format!("{PAIR}purpose robust(subject : Structure) {{ constraint subject.b >= 5mm }}\nstructure def Mid {{ sub i : Pair   purpose robust(self.i) }}\nstructure def Asm {{ sub m : Mid }}\n"),
            &["Asm"],
        )
        .trying("Asm.m.i.b", &l3()),
        &["Asm.m.i.b", "Asm.m/purpose[0]/constraint[0]", "Asm.m/purpose[0]/summary", "Asm.m/summary", "Asm/summary"],
    );
    show(
        "I13 through a made instance",
        Program::new(
            format!("{PAIR}structure def Gauge {{ param t : Length   constraint t >= 5mm }}\npurpose fits(subject : Structure) {{ constraint Gauge(t: subject.b).t > 0mm }}\nstructure def Asm {{ sub i : Pair   purpose fits(self.i) }}\n"),
            &["Asm"],
        )
        .trying("Asm.i.b", &l3()),
        &["Asm.i.b", "Asm/purpose[0]/constraint[0]", "Asm/purpose[0]/constraint[0]/made[0]/constraint[0]", "Asm/purpose[0]/summary", "Asm/summary"],
    );
    show(
        "I13 through an applied constraint definition",
        Program::new(
            format!("{PAIR}constraint def AtLeast {{\n    param v : Length\n    param lo : Length\n    v >= lo\n}}\npurpose thick(subject : Structure) {{\n    constraint AtLeast(v: subject.b, lo: 5mm)\n}}\nstructure def Asm {{ sub i : Pair   purpose thick(self.i) }}\n"),
            &["Asm"],
        )
        .trying("Asm.i.b", &l3()),
        &["Asm.i.b", "Asm/purpose[0]/constraint[0]", "Asm/purpose[0]/summary", "Asm/summary"],
    );
    // I14
    show(
        "I14 false-guarded members",
        Program::new(
            "structure def Tag { param k : Int = 7 }\nstructure def Asm {\n    param on : Bool = true\n    param off : Bool = false\n    param ub : Bool\n    let rc : Bool = not rd\n    let rd : Bool = not rc\n    param n : Int = auto\n    constraint n >= 3\n    constraint n <= 3\n    where off {\n        let x = n + 1\n        sub s : Tag\n        constraint n >= 5\n        let y = 1 where rc\n    }\n    let r = n * 2\n}\n",
            &["Asm"],
        )
        .trying("Asm.n", &[Value::Int(1), Value::Int(3), Value::Int(5)]),
        &["Asm.n", "Asm.x", "Asm.s", "Asm/constraint[0]", "Asm/constraint[1]", "Asm/constraint[2]", "Asm.y", "Asm/guard[0]", "Asm/guard[1]", "Asm.r", "Asm/summary"],
    );
    // I15/I16
    show(
        "I16 constraint not reading unknown (violated)",
        Program::new(
            "structure def Asm { param k : Length = 5mm   param t : Length = auto   constraint t >= 2mm   constraint t <= 4mm   let w = t * 2   constraint k >= 10mm }\n",
            &["Asm"],
        )
        .trying("Asm.t", &l3()),
        &["Asm.t", "Asm.w", "Asm/constraint[2]", "Asm/summary"],
    );
    show(
        "I16 no fitting candidate",
        Program::new(
            "structure def Asm { param k : Length = 5mm   param t : Length = auto   constraint t >= 2mm   constraint t <= 4mm   let w = t * 2   constraint t <= 3mm }\n",
            &["Asm"],
        )
        .trying("Asm.t", &[mm(1.0), mm(5.0)]),
        &["Asm.t", "Asm.w", "Asm/constraint[0]", "Asm/constraint[2]", "Asm/summary"],
    );
}
