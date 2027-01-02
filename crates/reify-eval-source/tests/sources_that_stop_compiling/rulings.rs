//! The ruling of docs/prds/instances-on-the-core.md or
//! docs/prds/solve-on-the-core.md that a second-output refusal rests on,
//! routed by its diagnostic code.
//!
//! A code the existing compile reuses is mapped only once every instance the
//! workspace sweep finds has been read and shown to rest on one ruling;
//! until then its refusals are unexplained.

use reify_core::DiagnosticCode;

/// A ruling or row of the PRD that makes the second output refuse, in the
/// order the list gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ruling {
    PrivateLet,
    ObjectiveInPurpose,
    AutoInPurpose,
    PurposeParameterKind,
    ValueAsPlace,
    AutoInSubBraces,
    PurposeLineMisplaced,
    BracesMemberForm,
    BracesLet,
    GuardReadsWhatItGuards,
    OneNameTwoKinds,
    OneNameTwiceInOneContext,
    CountReadsOwnElements,
    CountSource,
    AutoNotEvaluatedOnce,
    RecursionWithoutGuard,
    DuplicateDefinition,
    ConnectionEnds,
    UntypedAuto,
    PurposeApplication,
    FreeAutoOnValue,
    CostRobustnessTradeoff,
    ObjectiveChoosesNothing,
    ObjectiveReadsNoUnknown,
    ArgumentNamesAParameter,
}

impl Ruling {
    /// The ruling as the PRD names it.
    pub fn text(self) -> &'static str {
        match self {
            Self::PrivateLet => {
                "D13 item 14: a `let` that is not `pub` is read only by its own definition's text"
            }
            Self::ObjectiveInPurpose => "5.7: an objective inside a purpose is a compile error",
            Self::AutoInPurpose => "D13 item 22: `auto` inside a purpose is a compile error",
            Self::PurposeParameterKind => {
                "5.7 and D10(e): a purpose's parameter of kind Constraint or Field is refused at \
                 its declaration"
            }
            Self::ValueAsPlace => {
                "5.7 (design decision 9): a purpose's subject, or a `connect` end, that is a value \
                 held in a cell is a compile error"
            }
            Self::AutoInSubBraces => {
                "D13 item 21: `let x : T = auto`, or an `auto` constructor argument, written in a \
                 sub's braces is a compile error"
            }
            Self::PurposeLineMisplaced => {
                "D2 and D13 item 23: a purpose line in a sub's braces, a purpose's body or a trait \
                 is a compile error"
            }
            Self::BracesMemberForm => {
                "5.7, what a sub's braces may hold: a member form the braces may not hold is a \
                 compile error"
            }
            Self::BracesLet => {
                "D10(f): a `let` in a sub's braces is read only inside the braces, and repeats no \
                 member of the sub's definition"
            }
            Self::GuardReadsWhatItGuards => {
                "5.7: a guard that reads what it guards is a compile error"
            }
            Self::OneNameTwoKinds => {
                "rule E: one name declared as a collection and as a single sub is a compile error"
            }
            Self::OneNameTwiceInOneContext => {
                "D13 item 6: two declarations of one name in the same context are a compile error"
            }
            Self::CountReadsOwnElements => {
                "5.7 (design decision 10): a collection's count that reads its own elements is a \
                 compile error"
            }
            Self::CountSource => {
                "D13 item 2: a collection with no count constraint, or with more than one, is a \
                 compile error"
            }
            Self::AutoNotEvaluatedOnce => {
                "5.7 (design 6.3): `auto` in an arm, a lambda, a function body or a quantifier's \
                 body is a compile error"
            }
            Self::RecursionWithoutGuard => {
                "D13 item 13: a recursion through subs with no guard is a compile error"
            }
            Self::DuplicateDefinition => {
                "5.2 (#10891): a definition that repeats an earlier name in its module is an error"
            }
            Self::ConnectionEnds => {
                "section 15 item 7 and design decision 9: a connection's ends are ports of \
                 instances its declarer holds, and never a collection sub with `at`"
            }
            Self::UntypedAuto => "design 6.3: a `let` written `auto` has a declared type",
            Self::PurposeApplication => {
                "D2: a purpose line names a purpose in scope and gives each of its parameters one \
                 argument"
            }
            Self::FreeAutoOnValue => {
                "solve-on-the-core 5.7 and D14: `auto(free)` written for a value is a compile error"
            }
            Self::CostRobustnessTradeoff => {
                "solve-on-the-core 5.7 and D14: `cost_robustness_tradeoff` is not accepted"
            }
            Self::ObjectiveChoosesNothing => {
                "solve-on-the-core 5.7 and D14 (ruled 2026-12-13 and 2026-12-15): an objective that \
                 can choose nothing is a compile error naming the lines to write"
            }
            Self::ObjectiveReadsNoUnknown => {
                "solve-on-the-core 5.7 and D14 (ruled 2026-12-15): an objective that reads no \
                 unknown anywhere is a compile error, and nothing is inherited (2026-12-13)"
            }
            Self::ArgumentNamesAParameter => {
                "5.7, what a sub's braces may hold, row `name = expr` (#10871): an argument a sub \
                 writes, in its braces or its call form, names a parameter of its definition"
            }
        }
    }
}

/// The ruling a refusal with `code` rests on, when one ruling explains every
/// refusal with that code.
pub fn ruling(code: DiagnosticCode) -> Option<Ruling> {
    use DiagnosticCode as C;
    Some(match code {
        C::PrivateLetReadFromAnotherDefinition => Ruling::PrivateLet,
        C::ObjectiveInPurpose => Ruling::ObjectiveInPurpose,
        C::AutoInPurpose => Ruling::AutoInPurpose,
        C::PurposeParameterKindRefused => Ruling::PurposeParameterKind,
        C::PurposeSubjectNotAnInstance | C::ConnectEndNotAPlace => Ruling::ValueAsPlace,
        C::AutoInSubBraces => Ruling::AutoInSubBraces,
        C::PurposeApplicationMisplaced => Ruling::PurposeLineMisplaced,
        C::MemberFormForbiddenInBraces | C::SpecializationForbiddenDecl => Ruling::BracesMemberForm,
        C::BracesLetRepeatsDefinitionMember | C::BracesLetReadFromOutside => Ruling::BracesLet,
        C::GuardReadsGuardedMember => Ruling::GuardReadsWhatItGuards,
        C::OneNameDifferentMemberKinds => Ruling::OneNameTwoKinds,
        C::OneNameDeclaredTwiceInOneContext => Ruling::OneNameTwiceInOneContext,
        C::CollectionCountReadsOwnElements => Ruling::CountReadsOwnElements,
        C::CollectionCountHasNoSource | C::CollectionCountHasSeveralSources => Ruling::CountSource,
        C::AutoNotEvaluatedOnce => Ruling::AutoNotEvaluatedOnce,
        C::RecursiveSubWithoutGuard => Ruling::RecursionWithoutGuard,
        C::DuplicateDefinition => Ruling::DuplicateDefinition,
        C::ConnectEndNotAPort | C::ConnectEndOutsideDeclarer | C::AtOnCollectionSub => {
            Ruling::ConnectionEnds
        }
        C::UntypedAutoLet => Ruling::UntypedAuto,
        C::UnknownPurpose | C::PurposeArgumentUnknown | C::PurposeArgumentMissing => {
            Ruling::PurposeApplication
        }
        C::FreeAutoOnValue => Ruling::FreeAutoOnValue,
        C::CostRobustnessTradeoffNotAccepted => Ruling::CostRobustnessTradeoff,
        C::ObjectiveCanChooseNothing => Ruling::ObjectiveChoosesNothing,
        C::ObjectiveInert => Ruling::ObjectiveReadsNoUnknown,
        C::SubArgumentNamesNoParameter => Ruling::ArgumentNamesAParameter,
        _ => return None,
    })
}
