//! The second output of the new evaluation core: a program's definition list
//! and member tables, lowered from source. docs/prds/instances-on-the-core.md
//! section 5.2.
//!
//! The member forms are lowered from the syntax tree. Names and declared types
//! are read from the existing compile's output, which runs unchanged as the
//! resolver; its diagnostics are not forwarded, since the two lowerings
//! disagree by design on what compiles. The one exception is an error it
//! raised in a function's text, which it alone compiles (`function_errors`).
//!
//! The second output raises warnings of its own, coded, on a separate
//! channel, `SourceOutput::warnings`: a repeated braces assignment (leaf ψ₃,
//! docs/prds/solve-on-the-core.md), and an objective that reads an unknown
//! decided below beside what it can choose (leaf ψ₅). Its `diagnostics` keep every other
//! report, the expression compiler's warnings among them.

mod affect_closures;
mod affect_sources;
#[cfg(test)]
mod affects_test_support;
mod applied_constraint;
mod argument_holding;
mod argument_names;
mod argument_reads;
mod argument_texts;
mod assembled_unit;
mod auto_anchors;
mod auto_placement;
mod below_contents;
mod braces;
mod braces_let_types;
mod by_handed;
mod can_affect;
mod can_read;
mod claim_lines;
mod collection_counts;
mod connection;
mod constructor_auto;
mod constructor_sites;
mod count_constraint;
mod decided_below;
mod default_roots;
mod definition_forms;
mod definition_list;
mod definition_scope;
mod definition_units;
mod determinacy_intrinsic;
mod direct_reads;
mod expression_children;
mod forall_range;
mod foreign_text;
mod free_auto_value;
mod function_errors;
mod function_expressions;
mod gap_places;
mod group;
mod guard;
mod handed_in;
mod handed_paths;
mod hop_declarations;
mod inert_objective;
mod inherited_members;
mod inside;
mod instance_making;
pub mod let_frame;
mod link_groups;
mod local_scope;
mod located_term;
mod made_reads;
mod made_unknowns;
mod measure_split;
mod member_kind;
mod member_table;
mod module_context;
mod names;
mod objective;
mod objective_reports;
mod objective_terms;
mod padded_defaults;
mod path_arguments;
mod port_body;
mod precision;
mod program_modules;
mod purpose_application;
mod purpose_body;
mod purpose_definition;
mod purpose_parameters;
mod reached_directly;
mod reached_functions;
mod recursion;
mod reference_table;
mod refusal;
mod repeated_assignments;
mod repeated_names;
mod search_reads;
mod search_units;
mod specialisation;
mod specialisation_reports;
mod stdlib_modules;
mod structure_names;
mod sub_placement;
mod subject_path;
mod subject_reads;
mod table_affects;
mod table_collections;
mod table_frame;
mod table_reads;
mod table_walk;
mod tradeoff_objective;
mod type_arguments;
mod unit;
mod unit_content;
mod unit_id;
mod unseen_instances;
mod uses;
mod value_member_reads;
mod written_auto;
mod written_members;
mod written_subs;

use std::path::Path;

use reify_core::Diagnostic;

pub use argument_holding::{Holding, holding, own_argument_holds, own_by_name, own_by_path};
pub use argument_texts::ArgumentTexts;
pub use by_handed::ByHanded;
pub use can_read::{WrittenInstance, written_with_braces};
pub use connection::{ConnectEnd, Connection, Connector, EndAt};
pub use constructor_auto::ConstructorAuto;
pub use constructor_sites::{ConstructorSite, ConstructorSites, SiteArgument};
pub use decided_below::{Claim, ConstraintReads, DecidedBelow, Unclaimable};
pub use default_roots::default_roots;
pub use definition_list::{Definition, DefinitionForm, DefinitionList, Marks};
pub use forall_range::{CollectionRoot, ForallOver};
pub use group::BranchCondition;
pub use guard::Guard;
pub use handed_in::HandedIn;
pub use handed_paths::written_paths;
pub use link_groups::link_groups;
pub use member_kind::{MemberKind, is_geometry_type};
pub use precision::PrecisionLength;
pub use member_table::{
    CollectionMember, DeclaredType, KeyedEntry, Member, MemberOrigin, MemberTable, PortBody,
    Visibility, objective_text,
};
pub use names::Names;
pub use objective::{Sense, WrittenObjective};
pub use purpose_application::AppliedPurpose;
pub use purpose_parameters::{PurposeParameters, Subject, SubjectType};
pub use reference_table::{InstanceQuery, Reference, ReferenceRead, ReferenceRoot, ReferenceTable};
pub use refusal::SourceRefusal;
pub use search_reads::{Comparing, MeasureShape, MeasureUnit, SearchReads};
pub use sub_placement::{At, AutoParameter, WrittenAuto};
pub use table_affects::{
    ArgumentReads, BelowDirectly, BelowGiven, BelowGuards, BelowReach, BelowTies, BracesObjective,
    ClaimHops, EmptyHandedPath, GapPlace, GuardAffects, HandedPath, HopGuard, HopGuards,
    InputsReached, InstanceBelow, ObjectiveAffects, PlaceAffects, Reach, Reached, ReachedDirectly,
    Source, SourceAffects, TableAffects, TermAffects, TieClass, UnknownsRead, VerdictAt,
    WriterRead, WrittenValue,
};
pub use table_reads::{InputRead, ReadPlace, Readable, TableReads, UnlistedUnknown, WrittenReads};
pub use type_arguments::{TypeArgumentProblem, UnresolvedTypeArgument};
pub use unit::{Argument, ArgumentScope, PathArgument, Unit, Units};
pub use unit_content::UnitContent;
pub use unit_id::UnitId;

/// What the second output makes of a program.
#[derive(Debug, Clone)]
pub struct SourceOutput {
    pub definitions: DefinitionList,
    /// Every defect found, each coded. A defect in a member leaves the
    /// member in its table; a constraint not typed `Bool` stays there with
    /// no unit. A definition that repeats an earlier name in its module is
    /// reported and not listed. An error in a function's text is the existing
    /// compile's own, forwarded.
    pub diagnostics: Vec<Diagnostic>,
    /// The second output's own coded warnings, and nothing else: a braces
    /// body that assigns one target twice, unguarded
    /// (`RepeatedBracesAssignment`), and an objective that reads an unknown
    /// it does not choose (`ObjectiveReadsUnknownDecidedBelow`). Every other report, the expression
    /// compiler's warnings included, is in `diagnostics`.
    pub warnings: Vec<Diagnostic>,
}

/// Lower the program rooted at `entry_path`, whose text is `entry_source`
/// (`entry_path` need not exist; imports resolve from its directory).
// G-allow: the session layer (#10551) calls this in production; reify-eval-instances' unit tests and the corpus runner call it until then
pub fn compile_entry(entry_path: &Path, entry_source: &str) -> Result<SourceOutput, SourceRefusal> {
    let program = program_modules::ProgramModules::compile(entry_path, entry_source)?;
    let stdlib = if program.binds_against_stdlib() {
        Some(stdlib_modules::lowered().as_ref().map_err(Clone::clone)?)
    } else {
        None
    };
    let mut diagnostics = Vec::new();
    let mut warnings = Vec::new();
    let mut definitions = program.lower(
        stdlib_modules::compiled(),
        stdlib_modules::contexts()?,
        stdlib.map_or(&[], |stdlib| stdlib.definitions.as_slice()),
        &mut diagnostics,
        &mut warnings,
    )?;
    if let Some(stdlib) = stdlib {
        definitions.extend(stdlib.definitions.iter().cloned());
        diagnostics.extend(stdlib.errors.iter().cloned());
    }
    Ok(SourceOutput {
        definitions: DefinitionList::new(definitions),
        diagnostics,
        warnings,
    })
}
