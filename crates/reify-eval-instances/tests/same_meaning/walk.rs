//! The walk of one law: every pair it gives is compiled, each program asked
//! on fresh hosts in two orders, and the answers judged.

use reify_core::InstancePath;

use crate::asked::{Run, asked};
use crate::judge::{Side, broken, differing_by_order};
use crate::laws::Law;
use crate::pair::{Added, Held, Pair};
use crate::program::{Compiled, Program};
use crate::reached::{Reach, Reached};

/// How many failing pairs a failed walk prints in full.
const PRINTED: usize = 3;

/// What a walk covered.
#[derive(Debug, Default)]
pub struct Walked {
    pub pairs: u64,
    /// The things held of those pairs, each a comparison made.
    pub held: u64,
    pub reached: Reached,
}

/// Walks every pair `law` gives, prints what the walk reached, and fails if
/// a pair's programs answer otherwise than the law holds, or if the walk
/// reached nothing of a sort the law must reach.
pub fn walked(law: &Law) -> Walked {
    let mut walked = Walked::default();
    let mut failures = Vec::new();
    for pair in (law.pairs)() {
        if let Err(failed) = judged(&pair, &mut walked) {
            failures.push(failure(&pair, &failed));
        }
    }
    println!(
        "{} {}: {} pairs, {} held; {}",
        law.entry, law.name, walked.pairs, walked.held, walked.reached
    );
    assert!(
        failures.is_empty(),
        "{} {}: {} of {} pairs do not answer alike. The first {}:\n\n{}",
        law.entry,
        law.name,
        failures.len(),
        walked.pairs,
        failures.len().min(PRINTED),
        failures[..failures.len().min(PRINTED)].join("\n\n")
    );
    let missing = walked.reached.missing(law.must_reach);
    assert!(
        missing.is_empty(),
        "{} {}: the walk left these counts at zero, so its pass says nothing of them: {missing:?}",
        law.entry,
        law.name
    );
    walked
}

/// A way main is known to break a law, and the pairs that show it. The left
/// program of each is the way of writing that works.
pub struct Finding {
    pub what: &'static str,
    pub pairs: fn() -> Vec<Pair>,
}

/// Walks the pairs of `finding`, a way main is known to break `law`, and
/// prints what each shows. Fails if a pair answers as the law holds, since
/// the finding is closed there and the pair belongs among the law's own; or
/// if a pair's left program cannot be evaluated.
pub fn still_found(law: &Law, finding: &Finding) {
    let mut closed = Vec::new();
    for pair in (finding.pairs)() {
        match judged(&pair, &mut Walked::default()) {
            Ok(()) => closed.push(pair.what),
            Err(failed) => {
                assert!(
                    failed.program != Some(Written::Left),
                    "{} {}: the left program of a known finding cannot be evaluated:\n{}",
                    law.entry,
                    law.name,
                    failure(&pair, &failed)
                );
                println!(
                    "{} {}, known finding, {}: {}\n  {}",
                    law.entry,
                    law.name,
                    finding.what,
                    pair.what,
                    failed.told().join("\n  ")
                );
            }
        }
    }
    assert!(
        closed.is_empty(),
        "{} {}: these pairs of the known finding ({}) now answer alike. Move them among the \
         law's own pairs and drop them from the finding:\n{}",
        law.entry,
        law.name,
        finding.what,
        closed.join("\n")
    );
}

/// One of a pair's two programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    Left,
    Right,
}

/// Why a pair does not pass.
struct Failed {
    /// The program that could not be evaluated; none where both were, and
    /// what is held of the pair is broken.
    program: Option<Written>,
    problems: Vec<String>,
}

impl Failed {
    /// Each problem, naming the program that could not be evaluated.
    fn told(&self) -> Vec<String> {
        let of = match self.program {
            Some(Written::Left) => "the left program: ",
            Some(Written::Right) => "the right program: ",
            None => "",
        };
        self.problems
            .iter()
            .map(|problem| format!("{of}{problem}"))
            .collect()
    }
}

/// Judges `pair` and counts what it reached into `walked`; or why it does
/// not pass.
fn judged(pair: &Pair, walked: &mut Walked) -> Result<(), Failed> {
    walked.pairs += 1;
    let left_paths: Vec<&InstancePath> = pair.held.iter().flat_map(Held::left_paths).collect();
    let added: Vec<InstancePath> = pair.left_out.added.iter().map(Added::asked).collect();
    let right_paths: Vec<&InstancePath> = pair
        .held
        .iter()
        .flat_map(Held::right_paths)
        .chain(&added)
        .collect();
    let left = Evaluated::of(&pair.left, &left_paths, Written::Left)?;
    let right = Evaluated::of(&pair.right, &right_paths, Written::Right)?;
    let problems = broken(pair, &left.side(), &right.side());
    if !problems.is_empty() {
        return Err(Failed {
            program: None,
            problems,
        });
    }

    walked.held += pair.held.len() as u64;
    for path in &left_paths {
        for reach in Reach::of(left.forward.at(path)) {
            walked.reached.note(reach);
        }
    }
    for path in &added {
        if let Some(reach) = Reach::of_added(right.forward.at(path)) {
            walked.reached.note(reach);
        }
    }
    if left.forward.solves() + right.forward.solves() > 0 {
        walked.reached.note(Reach::Solved);
    }
    for held in &pair.held {
        if let Held::Alike {
            left: was,
            right: is,
        } = held
            && left.forward.at(was) != right.forward.at(is)
        {
            walked.reached.note(Reach::LeftOutApplied);
        }
    }
    Ok(())
}

/// One program of a pair, compiled and asked on two fresh hosts, in order
/// and in reverse.
struct Evaluated {
    default_roots: Vec<String>,
    forward: Run,
}

impl Evaluated {
    /// `program`, the one `written` names, asked for `paths`; or why it
    /// could not be evaluated: it does not compile, its core reported a
    /// fault of itself, or the two orders of asking answer differently.
    fn of(program: &Program, paths: &[&InstancePath], written: Written) -> Result<Self, Failed> {
        let unevaluated = |problems: Vec<String>| Failed {
            program: Some(written),
            problems,
        };
        let compiled: Compiled = program.compiled().map_err(|why| unevaluated(vec![why]))?;
        let forward =
            asked(&compiled, paths.iter().copied()).map_err(|why| unevaluated(vec![why]))?;
        let reverse =
            asked(&compiled, paths.iter().rev().copied()).map_err(|why| unevaluated(vec![why]))?;
        let by_order = differing_by_order(paths, &forward, &reverse);
        if !by_order.is_empty() {
            return Err(unevaluated(by_order));
        }
        Ok(Self {
            default_roots: compiled.default_root_names(),
            forward,
        })
    }

    fn side(&self) -> Side<'_> {
        Side {
            default_roots: &self.default_roots,
            run: &self.forward,
        }
    }
}

/// A failing pair as a failed walk prints it.
fn failure(pair: &Pair, failed: &Failed) -> String {
    format!(
        "{}\n  {}\n--- left program\n{}\n--- right program\n{}",
        pair.what,
        failed.told().join("\n  "),
        pair.left.text.trim_end(),
        pair.right.text.trim_end()
    )
}
