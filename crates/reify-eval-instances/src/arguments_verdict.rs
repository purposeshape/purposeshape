//! The built-in verdict on an instance's arguments (PRD 5.4). It reads, in
//! one batch, the cell of each parameter its declarer gave an argument and
//! the braces guard of each argument written under one. An argument whose
//! own guard is false is not given, and is skipped; a failed read blocks
//! it, its parameter's or its guard's (decision B5). A parameter the
//! instance's table declares that is absent makes it violated, about
//! exactly those parameters (D10(a)): the session layer (#10551) words that
//! verdict as "put the assignment under the same guard", since nothing else
//! makes it violated. Otherwise it is undetermined by every argument whose
//! value is undefined and is not the literal `undef` (D13 item 3), and by
//! every parameter whose presence is undetermined, each of its class; else
//! satisfied, as it is at a root, which is given none. It never takes part
//! in a solve (D13 item 4). An argument to a member that is an instance
//! answers this crate's failure naming an instance read as a value, as a
//! cell's read of one does.
//!
//! An argument whose own guard is undefined is given or not, undetermined,
//! so with its parameter absent the verdict is not violated by it: it is
//! undetermined, of the guard's class, read at the guard (D10(a) and D13
//! item 3 together; neither names that case alone).
//!
//! An argument written by path (`leaf.t = 5mm`, leaf ψ₃ #12085) is judged
//! here, on the instance its braces are written on, and never by the
//! instance that receives it. The same batch reads each sub the path passes
//! through, outermost first, below the instance, and then the parameter's
//! cell. A present sub is no cell and is passed through. The first absent
//! hop makes the verdict violated about that hop, never a cell below it (an
//! undefined own guard makes it undetermined instead, as above). A hop of
//! undetermined presence leaves the verdict undetermined of its class, and
//! a failed one blocks it. Past the hops the parameter is judged as one
//! given by name; its name is declared, since the second output checked it.
//!
//! An argument that names no parameter of the instance's definition (a name
//! the table does not declare, or a member that is no `param`, an instance
//! among them) is the second output's compile error
//! `SubArgumentNamesNoParameter` (PRD 5.7), so it reaches this verdict only
//! in a program carrying that error. There an undeclared name is counted as
//! a read of nothing, undefined of class other, and an argument to an
//! instance answers the failure the first paragraph names.

use reify_core::PathName;
use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
use reify_ir::Value;

use crate::cause::{Cause, Class, Undefined};
use crate::core_seam::{self, Answered};
use crate::declarations::{GIVEN, Given, INSTANCE};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::guards::{self, GuardReading};
use crate::kind_ids;
use crate::step_map;
use crate::subject_bindings::SubjectNames;
use crate::verdict::{Verdict, VerdictState};

pub(crate) struct ArgumentsVerdictKind;

impl Kind for ArgumentsVerdictKind {
    type Out = Verdict;
    const ID: KindId = kind_ids::ARGUMENTS_VERDICT;
    const VERSION: u32 = 4;

    async fn run(cx: &Cx) -> Produced<Verdict> {
        let given = match core_seam::need::<Vec<Given>, _>(cx, &Ref::binding(GIVEN)).await {
            Ok(given) => given,
            Err(answered) => return answered,
        };
        let of_instance = |step| Ref::binding(INSTANCE).step(step);
        let cells: Vec<Ref> = given
            .iter()
            .map(|given| below_instance(given.through.iter().chain([&given.parameter])))
            .collect();
        let hops: Vec<Vec<Ref>> = given.iter().map(|given| hops(&given.through)).collect();
        let guards: Vec<(u64, Ref)> = given
            .iter()
            .filter_map(|given| given.argument_guard)
            .map(|k| (k, of_instance(step_map::braces_guard(k))))
            .collect();
        let wanted: Vec<Ref> = cells
            .iter()
            .cloned()
            .chain(hops.iter().flatten().cloned())
            .chain(guards.iter().map(|(_, at)| at.clone()))
            .collect();
        let mut answers = core_seam::read_cells(cx, &wanted).await.into_iter();
        let cell_answers: Vec<Answered> = answers.by_ref().take(cells.len()).collect();
        let hop_answers: Vec<Vec<Answered>> = hops
            .iter()
            .map(|hops| answers.by_ref().take(hops.len()).collect())
            .collect();
        let mut guard_answers = guards.into_iter().zip(answers);
        let mut judged = Judged::default();
        for (((given, at), answered), (hops, hop_answers)) in given
            .iter()
            .zip(&cells)
            .zip(cell_answers)
            .zip(hops.iter().zip(hop_answers))
        {
            let mut undetermined_guard = None;
            if given.argument_guard.is_some() {
                let ((k, guard_at), guard) = guard_answers
                    .next()
                    .expect("one guard is read per guarded argument");
                match guards::reading(&guard_at, k, guard) {
                    GuardReading::Holds => {}
                    GuardReading::DoesNotHold => continue,
                    GuardReading::Failed => return core_seam::blocked_by(guard_at),
                    GuardReading::Undetermined(class) => {
                        undetermined_guard = Some((guard_at, class));
                    }
                }
            }
            match judged.through(hops, hop_answers, &undetermined_guard) {
                Ok(Through::Reached) => {}
                Ok(Through::Stopped) => continue,
                Err(answered) => return answered,
            }
            if let Err(answered) = judged.add(given, at, answered, undetermined_guard) {
                return answered;
            }
        }
        core_seam::value(judged.verdict(cells))
    }

    fn content(out: &Verdict) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &Verdict) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.about.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// The member reached from the instance through `names`, outermost first.
fn below_instance<'a>(names: impl IntoIterator<Item = &'a PathName>) -> Ref {
    names.into_iter().fold(Ref::binding(INSTANCE), |at, name| {
        at.step(step_map::member(name))
    })
}

/// Each sub a path passes through, outermost first, at its place below the
/// instance: `through`'s first name, then its first two, and so on. None
/// for an argument written by name.
fn hops(through: &[PathName]) -> Vec<Ref> {
    (1..=through.len())
        .map(|hop| below_instance(&through[..hop]))
        .collect()
}

/// Whether a path's hops let its parameter's cell be judged.
enum Through {
    /// Every hop is there: judge the parameter.
    Reached,
    /// A hop is absent or of undetermined presence, and is judged in the
    /// parameter's place.
    Stopped,
}

/// What the parameters given an argument come to so far.
#[derive(Default)]
struct Judged {
    /// Each declared parameter that is absent.
    absent: Vec<Ref>,
    /// Each parameter undefined, or of undetermined presence, with its
    /// class.
    undetermined: Vec<(Ref, Class)>,
}

impl Judged {
    /// Judges the hops of a path, each at its ref in `hops` as `answered`,
    /// outermost first, whose argument's guard is `undetermined_guard` where
    /// that guard is undefined: a present sub reads as no cell and is passed
    /// through. The first absent hop is absent in the parameter's place
    /// (undetermined of the guard's class under an undefined guard), the
    /// first of undetermined presence undetermined of its class, and a
    /// failed one blocks the verdict, its `Err`. A hop read as a value is a
    /// member the path cannot pass, the second output's compile error, and
    /// counts as a read of nothing, as an undeclared name does.
    #[allow(
        clippy::result_large_err,
        reason = "the Err is the body's answer, returned at once by value as every helper here returns it"
    )]
    fn through(
        &mut self,
        hops: &[Ref],
        answered: Vec<Answered>,
        undetermined_guard: &Option<(Ref, Class)>,
    ) -> Result<Through, Produced<Verdict>> {
        for (at, answered) in hops.iter().zip(answered) {
            match answered {
                Answered::NotACell => {}
                Answered::Failed => return Err(core_seam::blocked_by(at.clone())),
                Answered::Absent => {
                    match undetermined_guard {
                        Some(guard) => self.undetermined.push(guard.clone()),
                        None => self.absent.push(at.clone()),
                    }
                    return Ok(Through::Stopped);
                }
                Answered::PresenceUndetermined(class) => {
                    self.undetermined.push((at.clone(), class));
                    return Ok(Through::Stopped);
                }
                Answered::Value(..) | Answered::Undefined(_) => {
                    self.undetermined.push((at.clone(), Class::Other));
                    return Ok(Through::Stopped);
                }
            }
        }
        Ok(Through::Reached)
    }

    /// Judges the parameter `given`, read at `at` as `answered`, whose
    /// argument's guard is `undetermined_guard` where that guard is
    /// undefined, at its ref and of its class; `Err` is what the body
    /// answers instead.
    #[allow(
        clippy::result_large_err,
        reason = "the Err is the body's answer, returned at once by value as every helper here returns it"
    )]
    fn add(
        &mut self,
        given: &Given,
        at: &Ref,
        answered: Answered,
        undetermined_guard: Option<(Ref, Class)>,
    ) -> Result<(), Produced<Verdict>> {
        match answered {
            Answered::Failed => return Err(core_seam::blocked_by(at.clone())),
            Answered::NotACell => {
                return Err(core_seam::failed(
                    kind_ids::ARGUMENTS_VERDICT,
                    &InstanceFailure::NotBuilt(Unbuilt::InstanceAsValue),
                ));
            }
            Answered::Absent if given.declared => match undetermined_guard {
                Some(guard) => self.undetermined.push(guard),
                None => self.absent.push(at.clone()),
            },
            Answered::Undefined(undefined) if *undefined.cause() == Cause::LiteralUndef => {}
            Answered::Undefined(undefined) => {
                self.undetermined.push((at.clone(), undefined.class()))
            }
            Answered::PresenceUndetermined(class) => self.undetermined.push((at.clone(), class)),
            Answered::Absent | Answered::Value(Value::Undef, _) => {
                self.undetermined.push((at.clone(), Class::Other));
            }
            Answered::Value(..) => {}
        }
        Ok(())
    }

    /// The verdict, about `cells` unless it is violated, when it is about
    /// the absent parameters alone.
    fn verdict(self, cells: Vec<Ref>) -> Verdict {
        if !self.absent.is_empty() {
            return Verdict {
                state: VerdictState::Violated,
                about: self.absent,
                subjects: SubjectNames::default(),
            };
        }
        let state = match Undefined::read(self.undetermined) {
            Some(undefined) => VerdictState::Undetermined(undefined),
            None => VerdictState::Satisfied,
        };
        Verdict {
            state,
            about: cells,
            subjects: SubjectNames::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{InstancePath, PathName};
    use reify_eval_core::Ref;

    use crate::declarations::INSTANCE;
    use crate::member_kinds::MemberKinds;
    use crate::step_map;
    use crate::test_support::{compiled, in_entry};
    use crate::verdict::{Verdict, VerdictState};
    use crate::{Host, Settings};

    /// Paths through guarded subs: `TopP1off`'s `leaf` is absent, as is
    /// `TopDeep`'s `mid.leaf`, one hop further in; `TopP1`'s is there.
    const SOURCE: &str = "structure def Leaf { param t : Length = 3mm }\n\
                          structure def MidG { param has_leaf : Bool = true   sub leaf : Leaf \
                          where has_leaf }\n\
                          structure def TopP1 { sub m : MidG { leaf.t = 5mm } }\n\
                          structure def TopP1off { sub m : MidG { has_leaf = false   leaf.t = \
                          5mm } }\n\
                          structure def Outer { sub mid : MidG { has_leaf = false } }\n\
                          structure def TopDeep { sub s : Outer { mid.leaf.t = 4mm } }\n";

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    /// The verdict at `at`, under the root `root`.
    fn verdict_at(root: &str, at: &str) -> Verdict {
        let definitions = compiled(SOURCE);
        let mut host = Host::debugging();
        let loaded = host.load(
            &definitions,
            &MemberKinds::built(),
            &[in_entry(root)],
            &Settings::default(),
        );
        let path: InstancePath = at.parse().expect("a path");
        (*host
            .value_at::<Verdict>(&loaded, &path)
            .unwrap_or_else(|| panic!("`{at}` gives a verdict")))
        .clone()
    }

    #[test]
    fn a_path_through_an_absent_sub_is_violated_about_that_sub() {
        let verdict = verdict_at("TopP1off", "TopP1off.m/arguments");
        assert_eq!(verdict.state, VerdictState::Violated);
        assert_eq!(
            verdict.about,
            [Ref::binding(INSTANCE).step(step_map::member(&name("leaf")))],
            "about the absent `leaf`, not a cell below it"
        );
    }

    #[test]
    fn a_deeper_path_is_violated_about_its_first_absent_hop() {
        let verdict = verdict_at("TopDeep", "TopDeep.s/arguments");
        assert_eq!(verdict.state, VerdictState::Violated);
        assert_eq!(
            verdict.about,
            [Ref::binding(INSTANCE)
                .step(step_map::member(&name("mid")))
                .step(step_map::member(&name("leaf")))],
            "`mid` is there, so the verdict is about `mid.leaf`"
        );
    }

    #[test]
    fn the_receiver_s_own_verdict_does_not_judge_a_handed_argument() {
        let verdict = verdict_at("TopP1", "TopP1.m.leaf/arguments");
        assert_eq!(verdict.state, VerdictState::Satisfied);
        assert!(
            verdict.about.is_empty(),
            "`leaf`'s declarer gave it nothing, so it judges nothing: {:?}",
            verdict.about
        );
    }
}
