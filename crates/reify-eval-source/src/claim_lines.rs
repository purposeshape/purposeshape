//! Whether an unknown a line reads is decided below it, and the line that
//! would claim it (docs/prds/solve-on-the-core.md 5.7, 5.8;
//! docs/solve-specification.md 2.8; leaf ψ₅, #12089), as
//! [`crate::decided_below`] holds them.
//!
//! An unknown is decided below a reader where its owner, the instance whose
//! text writes its `auto`, is strictly below the reader's instance. The
//! reader's definition claims it by writing `auto` for it in the sub it is
//! under, by name or by path ([`crate::written_subs`]), where every step on
//! the way is a hop of a path by [`crate::hop_declarations`]' rule and the
//! last is a parameter; where none can, [`Unclaimable`] says why and what to
//! change. An unknown written as a `let` is set by nothing outside, however
//! it is held, so that reason comes before every other.

use reify_core::{DefinitionName, InstancePath, PathElement, PathName, PathStep};

use crate::decided_below::{Claim, ConstraintReads, DecidedBelow, Unclaimable};
use crate::definition_list::{Definition, DefinitionForm};
use crate::direct_reads::{DirectReads, Line, LineBraces, UnknownRead, lines};
use crate::hop_declarations::declared;
use crate::made_reads::{MadeDefinition, made_value};
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, DeclaredType, Member, MemberTable};
use crate::path_arguments::Declaration;
use crate::table_walk::named;
use crate::written_subs::{Form, WrittenSub, WrittenSubs};

/// The unknowns among `unknowns` that are decided below the instance at
/// `reader`, steps below the instance of the definition the line is written
/// in.
pub(crate) fn decided_below<'r, 'd>(
    unknowns: &'r [UnknownRead<'d>],
    reader: &[PathStep],
) -> impl Iterator<Item = &'r UnknownRead<'d>> {
    unknowns.iter().filter(move |unknown| {
        unknown.owner.len() > reader.len() && unknown.owner.starts_with(reader)
    })
}

/// The way the definition that writes a line could claim an unknown decided
/// below the line.
pub(crate) enum Way<'s> {
    /// In the sub, or the keyed entry, the unknown is under, which writes it
    /// as `written`.
    In {
        sub: &'s WrittenSub,
        /// The steps of that sub or entry.
        under: Vec<PathStep>,
        written: String,
    },
    No(Unclaimable),
}

impl<'s> Way<'s> {
    /// The way to claim `unknown`, which the walk of `reads` found decided
    /// below `line`, in the definition that writes the line, whose subs are
    /// written as `subs`.
    pub(crate) fn to(
        unknown: &UnknownRead<'_>,
        line: &Line<'_>,
        subs: &'s WrittenSubs,
        reads: &DirectReads<'_>,
    ) -> Self {
        if let Some(why) = of_a_let(unknown, reads) {
            return Self::No(why);
        }
        let at = &unknown.at[..];
        let FirstHop {
            under,
            declaration,
            target,
        } = match &line.braces {
            // What is decided below a line in braces is below the instance
            // they are written for.
            Some(braces) => FirstHop {
                under: braces.steps(),
                declaration: braces.declaration,
                target: braces.written.target,
            },
            None => match FirstHop::of(at, line.definition) {
                Ok(hop) => hop,
                Err(why) => return Self::No(why),
            },
        };
        if let Some(why) = blocked(at, under.len(), target, reads) {
            return Self::No(why);
        }
        let sub = subs.get(&under, declaration).unwrap_or_else(|| {
            panic!(
                "a single sub of a definition, or a keyed entry, has a text with a body to \
                 split, recorded as its table lists it: {}",
                place_text(&under)
            )
        });
        if sub.form() == Form::Call && at.len() > under.len() + 1 {
            return Self::No(Unclaimable::Call {
                sub: place_text(&under),
            });
        }
        Self::In {
            sub,
            written: place_text(&at[under.len()..]),
            under,
        }
    }

    fn claim(self) -> Claim {
        match self {
            Self::In { sub, written, .. } => Claim::Line(line(sub, &[&written])),
            Self::No(why) => Claim::None(why),
        }
    }
}

/// The sub or keyed entry an unknown is under, in the text that claims it.
struct FirstHop<'d> {
    /// The steps of the instance it writes.
    under: Vec<PathStep>,
    /// Which declaration of that instance, as [`LineBraces::declaration`]
    /// counts them.
    declaration: usize,
    target: &'d DeclaredType,
}

/// Why no line claims `unknown`, where the instance that decides it writes it
/// as a `let`.
fn of_a_let(unknown: &UnknownRead<'_>, reads: &DirectReads<'_>) -> Option<Unclaimable> {
    let UnknownRead {
        at,
        owner,
        decided_in,
        ..
    } = unknown;
    // One the instance writes as an argument is a parameter of the instance
    // it is for, further below.
    let [PathStep::Member(name)] = at.strip_prefix(&owner[..])? else {
        return None;
    };
    let decider = reads
        .definition(decided_in)
        .unwrap_or_else(|| panic!("the walk went into `{}`", decided_in.name().as_str()));
    (!decider.members.declares_parameter(name.as_str())).then(|| Unclaimable::Let {
        name: name.clone(),
        of: (*decided_in).clone(),
    })
}

/// Whether a constructor call `member`, of `definition`, is written as makes
/// the value it holds, so that the call can be given one argument more.
fn is_written_as_a_call(definition: &Definition, member: &Member) -> bool {
    let unit = member.unit.map(|unit| definition.units.get(unit));
    let made = unit.and_then(made_value);
    made.is_some_and(|made| matches!(made.definition, MadeDefinition::Bound(_)))
}

impl<'d> FirstHop<'d> {
    /// Where the unknown at `at`, read by a line of `definition`'s text, is
    /// claimed; why nowhere, where it is in no single sub and no keyed entry.
    fn of(at: &[PathStep], definition: &'d Definition) -> Result<Self, Unclaimable> {
        let members = &definition.members;
        let [PathStep::Member(first), inside @ ..] = at else {
            panic!("what is below an instance is read through a member of it: {at:?}");
        };
        let named = named(members, first);
        let member = match &named[..] {
            [only] => *only,
            // The walk reads on through a sub or a collection only where
            // nothing else has its name, so it went through a value.
            several => several
                .iter()
                .find(|member| is_value(member.kind))
                .unwrap_or_else(|| panic!("`{}` was read through a value", first.as_str())),
        };
        if in_match_arm(members, member) {
            return Err(Unclaimable::MatchArm {
                sub: place_text(&at[..1]),
            });
        }
        let hops = match (member.kind, &member.collection, inside) {
            (MemberKind::Sub, ..) => 1,
            (_, Some(CollectionMember::Keyed(_)), [PathStep::Element(PathElement::Key(_)), ..]) => {
                2
            }
            (MemberKind::Collection, ..) => {
                return Err(Unclaimable::Collection {
                    collection: place_text(&at[..1]),
                });
            }
            _ => {
                // A parameter's default is a value a writer may replace.
                let takes_it = !member.parameter && is_written_as_a_call(definition, member);
                let parameter = match inside {
                    [PathStep::Member(parameter)] if takes_it => Some(parameter.clone()),
                    _ => None,
                };
                return Err(Unclaimable::Value {
                    value: place_text(&at[..1]),
                    parameter,
                });
            }
        };
        Ok(Self {
            under: at[..hops].to_vec(),
            declaration: 0,
            target: &member.declared_type,
        })
    }
}

/// Whether `member`, one of `members`, its branches' included, is declared
/// in an arm of a `match`.
fn in_match_arm(members: &MemberTable, member: &Member) -> bool {
    members.iter().any(|group| {
        group.branches.iter().any(|branch| {
            let of_an_arm = group.kind == MemberKind::MatchGroup;
            of_an_arm && branch.iter().any(|held| std::ptr::eq(held, member))
                || in_match_arm(branch, member)
        })
    })
}

/// Whether a member of the kind `kind` holds a value the walk reads into.
fn is_value(kind: MemberKind) -> bool {
    matches!(kind, MemberKind::Cell | MemberKind::GeometryMember)
}

/// The sub `sub` with `written` claimed in it, each as [`Way::In`] gives it.
pub(crate) fn line(sub: &WrittenSub, written: &[&str]) -> String {
    sub.claiming(written)
        .expect("a call is given no path: `Way::to` answers why")
}

/// What stops a path into an instance of `target`, which holds the steps of
/// `at` from `from` on, on the way to the parameter it would end at. The walk
/// that gave `at` went into each instance on the way, so each has a
/// definition, which declares the name the next step goes on in.
fn blocked(
    at: &[PathStep],
    from: usize,
    target: &DeclaredType,
    reads: &DirectReads<'_>,
) -> Option<Unclaimable> {
    let inside = |name: &DefinitionName| {
        reads
            .definition(name)
            .unwrap_or_else(|| panic!("the walk went into `{}`", name.name().as_str()))
    };
    let DeclaredType::Definition(name) = target else {
        panic!("the walk went into the sub, so its definition resolved: {target:?}");
    };
    let mut holder = inside(name);
    for end in from..at.len() - 1 {
        let name = match &at[end..] {
            [PathStep::Member(name), ..] => name,
            // What only the sub's braces declare, its definition does not.
            [PathStep::Braces, PathStep::Member(value), ..] => {
                return Some(Unclaimable::BracesValue {
                    value: value.clone(),
                    sub: place_text(&at[..end]),
                });
            }
            _ => panic!("a collection's element is not gone past, and no other hop is left"),
        };
        let declared = declared(&holder.members, name.as_str());
        let place = || place_text(&at[..=end]);
        let hop = match &declared.members[..] {
            [only] => only,
            // As in [`FirstHop::of`]: a name declared more than once was read
            // through a value.
            several => several
                .iter()
                .find(|hop| matches!(hop, Declaration::Let | Declaration::NotASub(_)))
                .unwrap_or_else(|| panic!("`{}` was read through a value", place())),
        };
        holder = match hop {
            Declaration::Sub(next) => inside(next),
            Declaration::PrivateSub => {
                return Some(Unclaimable::PrivateSub {
                    sub: place(),
                    of: holder.name.clone(),
                });
            }
            Declaration::Collection(_) => {
                return Some(Unclaimable::Collection {
                    collection: place(),
                });
            }
            Declaration::Let | Declaration::NotASub(_) => {
                return Some(Unclaimable::Value {
                    value: place(),
                    parameter: None,
                });
            }
            Declaration::Unresolved => {
                panic!(
                    "the walk went into `{}`, so its definition resolved",
                    place()
                )
            }
        };
    }
    None
}

/// The constraints `definition`, whose subs are written as `subs`, writes
/// that read an unknown decided below them, in table order, its own before
/// those in braces. Where the source does not settle all a constraint reads,
/// what it does settle is listed. A purpose's are not: what its subjects are,
/// each application says.
pub(crate) fn of_constraints<'d>(
    definition: &'d Definition,
    subs: &WrittenSubs,
    reads: &DirectReads<'d>,
) -> Vec<ConstraintReads> {
    if definition.form != DefinitionForm::Structure {
        return Vec::new();
    }
    let constraints = lines(definition).into_iter();
    let constraints = constraints.filter(|line| line.member.kind.gives_verdict());
    constraints
        .filter_map(|line| {
            let reader = line.braces.as_ref().map(LineBraces::steps);
            let braces = reader.is_some().then_some(PathStep::Braces);
            let reader = reader.unwrap_or_default();
            let read = reads.of_line(&line);
            let unknowns: Vec<DecidedBelow> = decided_below(&read.unknowns, &reader)
                .map(|unknown| judged(unknown, &line, subs, reads))
                .collect();
            let number = u64::try_from(line.number).expect("a table's count is a u64");
            let own = braces.into_iter().chain([PathStep::Constraint(number)]);
            (!unknowns.is_empty()).then(|| ConstraintReads {
                at: reader.into_iter().chain(own).collect(),
                declaration: line.braces.as_ref().map_or(0, |braces| braces.declaration),
                unknowns,
            })
        })
        .collect()
}

/// `unknown`, decided below `line`, with the line that would claim it alone
/// in the definition that writes `line`, whose subs are written as `subs`.
fn judged(
    unknown: &UnknownRead<'_>,
    line: &Line<'_>,
    subs: &WrittenSubs,
    reads: &DirectReads<'_>,
) -> DecidedBelow {
    DecidedBelow {
        at: unknown.at.clone(),
        decided_in: unknown.decided_in.clone(),
        claim: Way::to(unknown, line, subs, reads).claim(),
    }
}

/// The place at `steps` below an instance, as its definition's text writes
/// it: `m.leaf.t`, `xs["k"].t`, and a list's count `m.xs.count`.
pub(crate) fn place_text(steps: &[PathStep]) -> String {
    if let [holder @ .., PathStep::Count(list)] = steps {
        let list = [holder, &[PathStep::Member(list.clone())]].concat();
        return format!("{}.count", place_text(&list));
    }
    let root = DefinitionName::new(None, PathName::new("D").expect("an identifier"));
    let path = InstancePath::from_steps(root, steps.to_vec())
        .unwrap_or_else(|error| panic!("a place below an instance is a path: {error}"))
        .to_string();
    let below = path.strip_prefix("D.");
    below
        .unwrap_or_else(|| panic!("the steps {steps:?} are a member's"))
        .to_string()
}
