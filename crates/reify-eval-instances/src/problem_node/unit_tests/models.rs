//! The models and builders the problem tests share: the problem of an
//! instance, built from source alone, and the Frame family of
//! solve-objectives/objective-term-links-only-what-it-reads. Each test file
//! imports them from here, so no test file reads another's.

use reify_core::{InstancePath, PathName};
use reify_eval_source::DefinitionList;

use crate::affect::ProblemRelation;
use crate::failure::InstanceFailure;
use crate::given_arguments::GivenArguments;
use crate::problem::Problem;
use crate::problem_node::problem_of;
use crate::test_support::{compiled, in_entry, written_by};
use crate::{Host, HostAnswer, MemberKinds, Settings};

pub(super) fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

/// The problem of the instance of `definition` that the sub `sub` of
/// `declarer` declares; of a root of `definition` with no declarer.
pub(super) fn problem(
    definitions: &DefinitionList,
    definition: &str,
    declarer: Option<(&str, &str)>,
) -> Result<Problem, InstanceFailure> {
    let table = &definitions
        .get(&in_entry(definition))
        .unwrap_or_else(|| panic!("the source defines {definition}"))
        .members;
    let (arguments, braces) = match declarer {
        Some((declarer, sub)) => {
            let (arguments, braces) = written_by(definitions, declarer, sub);
            (Some(arguments), braces)
        }
        None => (None, None),
    };
    problem_of(
        &in_entry(definition),
        table,
        arguments.as_ref().map(GivenArguments::Written),
        braces.as_ref(),
        &MemberKinds::built(),
    )
}

/// The problem of a root of `definition`, written in `source`.
pub(super) fn root_problem(source: &str, definition: &str) -> Problem {
    problem(&compiled(source), definition, None)
        .unwrap_or_else(|failure| panic!("{definition}'s problem is built: {failure:?}"))
}

/// Scenario S1's model, with declarers that give `gap` unguarded,
/// `auto`, and `auto` under a guard, and a guarded constraint.
pub(super) const SOURCE: &str = "structure def Vent { param w : Length   constraint w >= 2mm }\n\
     structure def Beam { param len : Length   param k : Length = auto   constraint len + k \
     == 50mm }\n\
     structure def Asm {\n    param thick : Bool = true   param n : Int = 2   param span : \
     Length = 40mm\n    param note : Length = 1mm   param gap : Length = auto\n    let base \
     : Length = auto\n    sub b : Beam where thick { len = auto }\n    sub vents : \
     List<Vent>\n    constraint vents.count == n\n    constraint base >= span\n    \
     constraint gap >= 1mm\n    minimize base\n    constraint base <= 100mm where thick\n}\n\
     structure def Top {\n    param s : Length = 30mm\n    sub asm : Asm { span = self.s   \
     note = self.s   gap = 3mm where self.s > 10mm   constraint base <= self.s * 2 }\n}\n\
     structure def Given { sub asm : Asm { gap = 3mm } }\n\
     structure def GivenAuto { sub asm : Asm { gap = auto } }\n\
     structure def GuardedAuto { param c : Bool = true   sub asm : Asm { gap = auto where \
     self.c } }\n";

/// solve-objectives/objective-term-links-only-what-it-reads, each model
/// with its constraints on `rail` and `post` and its own objective.
pub(super) fn frames() -> String {
    let body = "param rail : Length = auto   param post : Length = auto   constraint rail >= 5mm   \
                constraint rail <= 3mm   constraint post >= 2mm   constraint post <= 10mm";
    [
        ("Frame", "minimize rail + post"),
        ("FrameLet", "let total = rail + post   minimize total"),
        ("FrameTwo", "minimize rail   minimize post"),
        ("FrameProd", "minimize rail * post"),
        ("FrameScaled", "minimize 2 * (rail + post)"),
    ]
    .iter()
    .map(|(definition, objective)| {
        format!("structure def {definition} {{ {body}   {objective} }}\n")
    })
    .collect()
}

/// gap-cause-followed-through-let's LetForm and BracketLet, and a Beam
/// whose `k`'s solve is given `len`, given `len` by a call-form argument.
pub(super) const GAP_MODELS: &str = "structure def Vent { param w : Length = 2mm }\n\
     structure def LetForm { param p : Length   param n : Int = auto   sub xs : List<Vent>   \
     constraint n >= 1   constraint n <= 4   constraint xs.count == n   let y = xs[3].w + p   \
     constraint y > 0mm }\n\
     structure def BracketLet { param load : Force   param t : Length = auto   \
     constraint t == 5mm   let stress = load / (t * 20mm)   constraint stress <= 200MPa }\n\
     structure def Beam { param len : Length   param k : Length = auto   \
     constraint k >= len / 2   constraint k <= len }\n\
     structure def Asm { param u : Length = auto   sub b = Beam(len: u) }\n";

/// The relation the host answers with the problem at `path`, over `source`
/// loaded with the roots `roots` and no solve kind.
pub(super) fn answered_relation(source: &str, roots: &[&str], path: &str) -> ProblemRelation {
    let definitions = compiled(source);
    let roots: Vec<_> = roots.iter().map(|root| in_entry(root)).collect();
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &roots,
        &Settings::default(),
    );
    let at: InstancePath = path
        .parse()
        .unwrap_or_else(|error| panic!("{path} is a path: {error}"));
    match host.answer(&loaded, &at) {
        Ok(HostAnswer::Problem(answer)) => answer.relation,
        other => panic!("the host answers a problem at {path}: {other:?}"),
    }
}
