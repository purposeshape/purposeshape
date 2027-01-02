//! An unknown a line reads directly that an instance below the line's own
//! decides, and the line that would claim it
//! (docs/prds/solve-on-the-core.md 5.7, 5.8; docs/solve-specification.md
//! 2.8; leaf ψ₅, #12089).
//!
//! An unknown is decided below a reader where its owner, the instance whose
//! text writes its `auto`, is strictly below the reader's instance. The
//! reader's definition claims it by writing `auto` for it in the sub it is
//! under, by name or by path ([`crate::written_subs`]), where every step on
//! the way is a hop of a path by [`crate::hop_declarations`]' rule and the
//! last is a parameter; where none can, [`Unclaimable`] says why and what to
//! change.

use std::fmt;

use reify_core::{DefinitionName, InstancePath, PathElement, PathName, PathStep};

use crate::definition_list::{Definition, DefinitionForm};
use crate::direct_reads::{DirectReads, LineBraces, UnknownRead, lines};
use crate::hop_declarations::declared;
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, DeclaredType};
use crate::path_arguments::Declaration;
use crate::table_walk::named;
use crate::written_subs::{Form, WrittenSub, WrittenSubs};

/// An unknown a line reads directly, decided below it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DecidedBelow {
    /// Where its value is, by steps below the instance of the definition the
    /// line is written in, as a reader writes them.
    pub at: Vec<PathStep>,
    /// The definition of the instance that decides it.
    pub decided_in: DefinitionName,
    pub claim: Claim,
}

/// How the definition a line is written in would take an unknown decided
/// below it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Claim {
    /// By this line in place of the sub's: the sub as written, with the
    /// claim added.
    Line(String),
    /// By no line.
    None(Unclaimable),
}

/// Why no line of a definition claims an unknown decided below it. Its text
/// says so, and what to change.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Unclaimable {
    /// It is inside a value, not a sub.
    Value {
        value: String,
        /// The parameter the call that makes the value could be given, where
        /// the unknown is one of the value's own and the definition writes
        /// the value.
        parameter: Option<PathName>,
    },
    /// It is inside an element of a collection, where a path does not go.
    Collection { collection: String },
    /// Its sub is written as a call, which takes no path.
    Call { sub: String },
    /// It is inside a sub that is `priv` to another definition.
    PrivateSub { sub: String, of: DefinitionName },
    /// It is a `let`, which nothing outside sets.
    Let { name: PathName, of: DefinitionName },
}

impl fmt::Display for Unclaimable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value {
                value,
                parameter: None,
            } => write!(
                f,
                "{value} is a value and a call takes no path yet; declare it as a sub to decide \
                 it here"
            ),
            Self::Value {
                value,
                parameter: Some(parameter),
            } => write!(
                f,
                "{value} is a value; write `{}: auto` in the call that makes it, or declare it \
                 as a sub, to decide it here",
                parameter.as_str()
            ),
            Self::Collection { collection } => write!(
                f,
                "{collection} is a collection and a path goes through none yet; declare the part \
                 as a sub of its own to decide it here"
            ),
            Self::Call { sub } => write!(
                f,
                "{sub} is written as a call and a call takes no path yet; write it with braces \
                 to decide it here"
            ),
            Self::PrivateSub { sub, of } => write!(
                f,
                "{sub} is a `priv` sub of {}; write it there without `priv` to decide it here",
                of.name().as_str()
            ),
            Self::Let { name, of } => write!(
                f,
                "{} is a `let`, which is set where it is written; declare it as a `param` of {} \
                 to decide it here",
                name.as_str(),
                of.name().as_str()
            ),
        }
    }
}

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

/// The way `definition`, whose subs are written as `subs`, could claim an
/// unknown below it.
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
    /// The way to claim the unknown at `at`, steps below an instance of
    /// `definition` as the walk of `reads` gives them.
    pub(crate) fn to(
        at: &[PathStep],
        definition: &Definition,
        subs: &'s WrittenSubs,
        reads: &DirectReads<'_>,
    ) -> Self {
        let (under, key) = match at {
            [PathStep::Member(_), PathStep::Element(element), ..] => (&at[..2], Some(element)),
            _ => (&at[..1], None),
        };
        let [PathStep::Member(first), ..] = under else {
            panic!("an unknown below is read through a member: {at:?}");
        };
        let members = named(&definition.members, first);
        let member = members
            .first()
            .unwrap_or_else(|| panic!("`{}` is read through the member", first.as_str()));
        let target = match (member.kind, &member.collection, key) {
            (MemberKind::Sub, _, None) => &member.declared_type,
            (_, Some(CollectionMember::Keyed(_)), Some(PathElement::Key(_))) => {
                &member.declared_type
            }
            (MemberKind::Collection, ..) => {
                return Self::No(Unclaimable::Collection {
                    collection: place_text(&at[..1]),
                });
            }
            _ => {
                let parameter = match &at[1..] {
                    [PathStep::Member(parameter)] if !member.parameter => Some(parameter.clone()),
                    _ => None,
                };
                return Self::No(Unclaimable::Value {
                    value: place_text(&at[..1]),
                    parameter,
                });
            }
        };
        if let Some(why) = blocked(at, under.len(), target, reads) {
            return Self::No(why);
        }
        let key = key.and_then(|element| match element {
            PathElement::Key(key) => Some(key.as_str()),
            _ => None,
        });
        let sub = subs.get(first.as_str(), key).unwrap_or_else(|| {
            panic!(
                "`{}` writes the sub `{}` once in its own text, where a read of it is followed",
                definition.name.name().as_str(),
                first.as_str()
            )
        });
        let written = place_text(&at[under.len()..]);
        if sub.form() == Form::Call && at.len() > under.len() + 1 {
            return Self::No(Unclaimable::Call {
                sub: place_text(under),
            });
        }
        Self::In {
            sub,
            under: under.to_vec(),
            written,
        }
    }

    fn claim(self) -> Claim {
        match self {
            Self::In { sub, written, .. } => Claim::Line(line(sub, &[&written])),
            Self::No(why) => Claim::None(why),
        }
    }
}

/// The sub `sub` with `written` claimed in it, each as [`Way::In`] gives it.
pub(crate) fn line(sub: &WrittenSub, written: &[&str]) -> String {
    sub.claiming(written)
        .expect("a call is given no path: `Way::to` answers why")
}

/// What stops a path into an instance of `target`, which holds the steps of
/// `at` from `from` on, before the parameter it would end at.
fn blocked(
    at: &[PathStep],
    from: usize,
    target: &DeclaredType,
    reads: &DirectReads<'_>,
) -> Option<Unclaimable> {
    let inside = |name: &DefinitionName| {
        reads
            .definition(name)
            .unwrap_or_else(|| panic!("`{}` was read into", name.name().as_str()))
    };
    let DeclaredType::Definition(name) = target else {
        panic!("a sub that was read into declares a definition: {target:?}");
    };
    let mut holder = inside(name);
    for end in from..at.len() {
        let PathStep::Member(name) = &at[end] else {
            panic!("a hop that is no collection is a member: {at:?}");
        };
        let declared = declared(&holder.members, name.as_str());
        if end + 1 == at.len() {
            return (!declared.parameter).then(|| Unclaimable::Let {
                name: name.clone(),
                of: holder.name.clone(),
            });
        }
        let place = || place_text(&at[..=end]);
        holder = match declared.members.first() {
            Some(Declaration::Sub(next)) => inside(next),
            Some(Declaration::PrivateSub) => {
                return Some(Unclaimable::PrivateSub {
                    sub: place(),
                    of: holder.name.clone(),
                });
            }
            Some(Declaration::Collection(_)) => {
                return Some(Unclaimable::Collection {
                    collection: place(),
                });
            }
            Some(Declaration::Let | Declaration::NotASub(_)) => {
                return Some(Unclaimable::Value {
                    value: place(),
                    parameter: None,
                });
            }
            Some(Declaration::Unresolved) | None => {
                panic!("`{}` was read into", place())
            }
        };
    }
    None
}

/// A constraint of a definition's text that reads unknowns decided below it.
/// It only checks them (ruled 2026-11-25), so where it is violated or
/// undetermined its report names each, and the line that would claim it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstraintReads {
    /// Its typed steps below an instance of the definition: one of its own,
    /// or one of those it writes in the braces of a sub or a keyed entry,
    /// `m/braces/constraint[k]`.
    pub at: Vec<PathStep>,
    /// Each unknown it reads directly that is decided below it, in the order
    /// first read; never none. Each has a line of its own.
    pub unknowns: Vec<DecidedBelow>,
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
                .map(|unknown| DecidedBelow::of(unknown, definition, subs, reads))
                .collect();
            let number = u64::try_from(line.number).expect("a table's count is a u64");
            let own = braces.into_iter().chain([PathStep::Constraint(number)]);
            (!unknowns.is_empty()).then(|| ConstraintReads {
                at: reader.into_iter().chain(own).collect(),
                unknowns,
            })
        })
        .collect()
}

impl DecidedBelow {
    /// `unknown`, which a line of `definition`, whose subs are written as
    /// `subs`, reads.
    pub(crate) fn of(
        unknown: &UnknownRead<'_>,
        definition: &Definition,
        subs: &WrittenSubs,
        reads: &DirectReads<'_>,
    ) -> Self {
        Self {
            at: unknown.at.clone(),
            decided_in: unknown.decided_in.clone(),
            claim: Way::to(&unknown.at, definition, subs, reads).claim(),
        }
    }
}

/// The place at `steps` below an instance, as its definition's text writes
/// it: `m.leaf.t`, `xs["k"].t`.
pub(crate) fn place_text(steps: &[PathStep]) -> String {
    let root = DefinitionName::new(None, PathName::new("D").expect("an identifier"));
    let path = InstancePath::from_steps(root, steps.to_vec())
        .unwrap_or_else(|error| panic!("a place below an instance is a path: {error}"))
        .to_string();
    let below = path.strip_prefix("D.");
    below
        .unwrap_or_else(|| panic!("the steps {steps:?} are a member's"))
        .to_string()
}
