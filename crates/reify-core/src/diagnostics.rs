use std::fmt;

mod unbounded_auto;
pub use unbounded_auto::{BoundSide, UnboundedSide, unbounded_auto_clause};

/// A byte-offset span in source code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceSpan {
    /// Byte offset of the start of the span.
    pub start: u32,
    /// Byte offset of the end of the span (exclusive).
    pub end: u32,
}

impl SourceSpan {
    pub fn new(start: u32, end: u32) -> Self {
        debug_assert!(start <= end);
        Self { start, end }
    }

    pub fn empty(offset: u32) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    pub fn len(&self) -> u32 {
        self.end - self.start
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// The raw `usize` byte-offset value that identifies the prelude sentinel.
    ///
    /// Equals `u32::MAX as usize` — the value you get when casting
    /// `SourceSpan::prelude().start` or `SourceSpan::prelude().end` to `usize`.
    /// Both `reify_core::byte_offset_to_line_col` and
    /// `gui::engine::offset_to_line_col_fast` check for this exact value and
    /// return `(1, 1)` without further computation.
    ///
    /// Prefer this constant over a bare `u32::MAX as usize` literal so the
    /// sentinel contract is expressed in one canonical location.
    pub const PRELUDE_SENTINEL_OFFSET: usize = u32::MAX as usize;

    /// A sentinel span used for prelude-originated entries that have no
    /// meaningful byte-offset in the current compilation unit.
    ///
    /// The value `{ start: u32::MAX, end: u32::MAX }` is guaranteed to fall
    /// outside any real source (files are bounded well below 4 GiB in
    /// practice).  Use [`SourceSpan::is_prelude`] to detect this sentinel
    /// before converting offsets to line/column positions.
    ///
    /// # Renderer behaviour
    ///
    /// - Both `reify_core::byte_offset_to_line_col` and the GUI/LSP fast path
    ///   (`gui::engine::offset_to_line_col_fast`) short-circuit the prelude
    ///   sentinel ([`SourceSpan::PRELUDE_SENTINEL_OFFSET`]) to `(1, 1)` — the
    ///   same "no user-file location" fallback the GUI's `diagnostics_to_info`
    ///   (`gui/src-tauri/src/engine.rs`) uses when no labels are present.  This
    ///   prevents a `debug_assert` panic
    ///   (debug builds) and a silent past-last-line mis-report (release builds).
    /// - Ad-hoc offset converters that do **not** route through one of those
    ///   helpers (e.g. `reify_lsp::convert::offset_to_position`) apply
    ///   `offset.min(source.len())` clamping instead, producing an EOF-position
    ///   rather than `(1, 1)`.  Callers using such converters must guard with
    ///   [`SourceSpan::is_prelude`] before the offset conversion.
    /// - The provenance truth for prelude-originated entries is carried by the
    ///   label *message* (e.g. "defined in stdlib prelude"), not the span
    ///   coordinates.  For explicit control over presentation, check
    ///   [`SourceSpan::is_prelude`] and substitute a "no user-file location"
    ///   message rather than relying on any numeric fallback.
    pub fn prelude() -> Self {
        Self {
            start: u32::MAX,
            end: u32::MAX,
        }
    }

    /// Returns `true` if this span is the prelude sentinel produced by
    /// [`SourceSpan::prelude`].
    pub fn is_prelude(&self) -> bool {
        self.start == u32::MAX && self.end == u32::MAX
    }

    /// Merge two spans into one covering both.
    pub fn merge(self, other: SourceSpan) -> SourceSpan {
        SourceSpan {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

/// Severity level for diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
// Explicit rename keeps wire format PascalCase even if a future variant uses a non-PascalCase identifier.
#[cfg_attr(feature = "serde", serde(rename_all = "PascalCase"))]
pub enum Severity {
    /// Informational note.
    Info,
    /// Warning — something suspicious but not an error.
    Warning,
    /// Error — prevents compilation or evaluation.
    Error,
}

impl Severity {
    /// Canonical wire/log format string for this severity.
    ///
    /// Returns `"Error"`, `"Warning"`, or `"Info"` (PascalCase).
    ///
    /// This is the **single source of truth** for how severity appears in
    /// `DiagnosticInfo.severity` (wire format) and in structured log fields.
    /// It MUST stay in lock-step with the `#[serde(rename_all = "PascalCase")]`
    /// derive on this enum — a feature-gated cross-check in the inline tests
    /// (`#[cfg(feature = "serde")]`) is pinned by a unit test.
    ///
    /// Note: `Display` intentionally keeps lowercase (`"error"`, `"warning"`,
    /// `"info"`) for CLI/human-readable output (`reify check`/`build` print
    /// `{severity}: {message}`); the MCP wire uses `as_wire_str` alone. The CLI
    /// MCP transport that once put `Display` on the wire (#2638) was deleted by #6665.
    #[inline]
    pub fn as_wire_str(self) -> &'static str {
        match self {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
            Severity::Info => "Info",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Severity::Info => write!(f, "info"),
            Severity::Warning => write!(f, "warning"),
            Severity::Error => write!(f, "error"),
        }
    }
}

/// Typed identifier for the *kind* of diagnostic emitted, decoupled from the
/// human-readable message text.
///
/// Consumers (tests, the MCP wire layer, the LSP) match on the code, never on
/// the text of `Diagnostic.message`, so rewording a message breaks none of
/// them. The serde wire form is the variant identifier
/// (`rename_all = "PascalCase"`, feature-gated like [`Severity`]). It is
/// pinned for every variant by
/// `tests::every_code_has_one_wire_name_and_attaches_at_every_severity`.
///
/// Adding a variant is non-breaking (`#[non_exhaustive]`). Its doc is one
/// `///` line, `<Severity>: <meaning>.`, naming the severity its emitters
/// use, since severity is set where a diagnostic is built, not derived from
/// the code. A variant's emitters are `git grep DiagnosticCode::<Name>`. Its
/// PRD-prose mnemonic, if it has one, is its [`Self::MNEMONICS`] row. The
/// `diagnostic-code-*` rows of
/// `tests/infra/adoption-ratchet.manifest` keep Origin lines, doc mnemonics
/// and per-variant tests out of this file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::VariantArray)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "PascalCase"))]
#[non_exhaustive]
pub enum DiagnosticCode {
    /// Error: a sub-component accessed through a trait does not implement that trait.
    TraitNotImplemented,
    /// Error: a trait name resolves to no trait.
    UnresolvedTrait,
    /// Error: a trait refinement chain exceeds the depth limit.
    TraitRefinementChainTooDeep,
    /// Error: two traits require conflicting types for one member.
    ConflictingTraitRequirements,
    /// Error: two traits require conflicting sub-components for one name.
    ConflictingTraitSubRequirements,
    /// Error: two traits provide different let expressions for one name.
    ConflictingTraitLetBindings,
    /// Error: two traits provide different defaults for one member.
    ConflictingTraitDefaults,
    /// Error: a structure lacks a member its trait requires.
    MissingRequiredMember,
    /// Error: a structure lacks a sub-component its trait requires.
    MissingRequiredSubComponent,
    /// Error: a member's type differs from the type its trait requires.
    TypeMismatchForTraitMember,
    /// Error: a local enum shadows the structure type a trait member requires.
    ShadowedNameTraitObligation,
    /// Error: a type does not conform to a trait it must satisfy.
    TypeNotConformingToTrait,
    /// Error: a geometry argument to a Bounded trait parameter is not Bounded.
    GeometryUnbounded,
    /// Error: a profile-consuming geometry op receives a geometry that is no profile.
    GeometryProfileRequired,
    /// Error: a fillet's edge selector resolves to zero edges.
    EmptyEdgeSelection,
    /// Error: a constraint evaluates to false or to a non-boolean value.
    ConstraintViolated,
    /// Warning (Error if unexpected, Info if unmeasured): a constraint is undecidable.
    ConstraintIndeterminate,
    /// Error: the solver finds no assignment that satisfies the constraints.
    ConstraintUnsatisfiable,
    /// Error: an exact solve finds two solutions that disagree on a strict auto.
    ConstraintNonUnique,
    /// Error: interval contraction proves before solving that no point fits.
    ConstraintRefuted,
    /// Error: the continuous solve stops at a stationary point that is infeasible.
    SolverInfeasible,
    /// Error: the continuous solve uses its whole iteration budget unconverged.
    SolverBudgetExhausted,
    /// Error: a constraint argument's type does not conform to its parameter type.
    ConstraintArgTypeMismatch,
    /// Error: a field declaration uses the unsupported `sampled` source form.
    FieldSampledV02,
    /// Error: a field declaration uses the unsupported `imported` source form.
    FieldImportedV02,
    /// Error: an imported field's source file cannot be read.
    FieldImportFailed,
    /// Warning: a sampled field is queried outside its bounds and returns Undef.
    FieldOutOfBounds,
    /// Warning: a sampled field's runtime config fails to parse or is invalid.
    FieldSampledInvalidConfig,
    /// Error: the points given to from_samples are not a uniform 1-D grid.
    FieldSamplesNotGrid,
    /// Error: an analytical field's body does not convert to its declared codomain.
    FieldCodomainMismatch,
    /// Error: a function parameter's default has a type other than the parameter's.
    FnParamDefaultTypeMismatch,
    /// Warning: a function body's type disagrees with its explicit return annotation.
    FnReturnTypeMismatch,
    /// Warning: a function needs a return annotation its body or bodiless form lacks.
    FnReturnTypeUnannotated,
    /// Error: a parameter's initializer type disagrees with its declared type.
    ParamDefaultTypeMismatch,
    /// Error: a collection literal's kind does not match the expected type's kind.
    CollectionLiteralKindMismatch,
    /// Error: a let binding's initializer type disagrees with its annotation.
    LetAnnotationTypeMismatch,
    /// Warning: a member-access chain is deeper than the deep dot-chain threshold.
    DeepDotChain,
    /// Warning: an unsupported interpolation method falls back to linear.
    InterpolationDeferred,
    /// Error: from_samples receives an interpolation method it does not support.
    InterpMethodUnsupported,
    /// Error: two scalar operands carry incompatible dimensions.
    DimensionMismatch,
    /// Error: a type is written as bare `Scalar`, with no quantity argument.
    BareScalarType,
    /// Warning: a child-scope binder shadows a name from an enclosing scope.
    Shadowing,
    /// Error or Warning: a module's own definition shadows a name a std module defines.
    StdlibNameShadowed,
    /// Error: a name only std modules define is used with none of them imported.
    StdNameNotImported,
    /// Error: an import names a std module the standard library does not have.
    UnknownStdModule,
    /// Error: a module imports bare `std` rather than a std module.
    BareStdImport,
    /// Warning: two modules a compile sees define one name in one kind.
    DefinitionCollision,
    /// Error: two modules of one program declare a field of the same name.
    DuplicateProgramField,
    /// Error: a unit name is declared twice, against the stdlib prelude, an imported module or this module.
    DuplicateUnitDeclaration,
    /// Warning: a declared geometry trait is taken as a user assertion, unchecked.
    TraitUserAsserted,
    /// Warning: a named topology selector resolves to the empty selection.
    TopologyTagStale,
    /// Error: a selector composition mixes operands of different selector kinds.
    SelectorKindMismatch,
    /// Error: no overload of a called user function accepts the argument types.
    NoMatchingOverload,
    /// Error: a builtin call passes an argument of a definitely wrong type.
    ArgTypeMismatch,
    /// Error: a structure constructor gets a named argument that names no parameter.
    CtorUnknownField,
    /// Error: a structure constructor gets more arguments than it declares parameters.
    CtorArity,
    /// Warning: an attribute selector matches zero or mixed sub-shapes after an edit.
    TopologyAttributeStale,
    /// Warning: an attribute selector matches several pieces of one split sub-shape.
    TopologyAttributeAmbiguousAfterSplit,
    /// Info: tied peer faces make an attribute's local index fragile under edits.
    TopologyAttributeLocalIndexReassigned,
    /// Info: a kernel op reports lost topology correspondence.
    TopologyCorrespondenceDropped,
    /// Error: a specialization body declares a param, port or sub.
    SpecializationForbiddenDecl,
    /// Error: the old compiler meets an assignment by path in a sub's braces.
    AssignmentPathNotSupported,
    /// Error: a derived sub (mirror of / image of) parses but is not compiled yet.
    DerivedSubNotCompiled,
    /// Error: too many in-scope structures satisfy an auto type parameter's bound.
    AutoTypeParamPoolOverflow,
    /// Error: no candidate satisfies an auto type parameter's bound and constraints.
    AutoTypeParamNoCandidate,
    /// Error: a strict auto type parameter has several feasible candidates.
    AutoTypeParamAmbiguous,
    /// Warning: an auto(free) type parameter picks the first of several candidates.
    AutoTypeParamNonUnique,
    /// Warning: the auto type-parameter search exceeds its depth bound.
    AutoTypeParamDepthBoundExceeded,
    /// Warning: the auto type-parameter cross-product exceeds its size cap.
    AutoTypeParamCrossProductSizeExceeded,
    /// Error: the fallback auto type-parameter assignment is jointly infeasible.
    AutoTypeParamBoundedInfeasible,
    /// Error: an auto type parameter's chosen candidate cannot be built.
    AutoTypeParamCandidateNotConstructible,
    /// Warning: an auto constraint reads a cell not reducible at compile time.
    AutoTypeParamConstraintUnevaluated,
    /// Error: a purpose body contains a let binding.
    PurposeLetUnsupported,
    /// Error: a mechanism's joint-parent graph forms a closed chain.
    KinematicClosedChain,
    /// Error: a mechanism body attaches a solid the mechanism already holds.
    MechanismDuplicateSolid,
    /// Error: a mechanism's closing edge is parented to world, so no joint closes it.
    MechanismWorldParentedClosure,
    /// Error: bind, dim or sweep receives a coupling or fixed joint.
    MechanismNonDrivingJoint,
    /// Warning: loop closure meets a rank-deficient Jacobian.
    KinematicSingularity,
    /// Error: a closure loop has fewer free DOFs than loop residuals.
    KinematicOverconstrained,
    /// Warning: a closure loop has more free DOFs than loop residuals.
    KinematicUnderconstrained,
    /// Warning: an imported geometry's tolerance promise misses downstream demand.
    ImportedTolerancePromiseInsufficient,
    /// Warning: an imported geometry promises zero tolerance.
    InputTolerancePromiseIsZero,
    /// Warning: a realization chain runs longer than the long-chain threshold.
    LongChainRealization,
    /// Error: no kernel chain produces the requested representation for an op.
    NoKernelChain,
    /// Warning: a kernel pragma's kernel cannot serve the op, so default selection runs.
    KernelPragmaUnsatisfiable,
    /// Error: a kernel pinned in reify.toml is not registered in this build.
    PinnedKernelMissing,
    /// Warning: a registered kernel is not pinned in reify.toml.
    UnpinnedKernelLoaded,
    /// Error: a pinned kernel version differs from its adapter's version.
    KernelVersionMismatch,
    /// Error: a geometry query needs a representation the geometry is not realized as.
    QueryNotSupportedOnRepr,
    /// Error: a declared type name resolves in no compile-time context.
    UnresolvedType,
    /// Error: a generic function signature names an unknown type.
    FnUnknownTypeParam,
    /// Error: a generic enum's variant payload names an unknown type.
    EnumUnknownTypeParam,
    /// Error: a type parameter is used against its dimension kind.
    DimParamKind,
    /// Error: an operator needs a compound dimension of a dimension parameter.
    DimParamCompound,
    /// Error: a generic call binds one type parameter to two different types.
    FnTypeArgConflict,
    /// Error: a recovery combinator's default does not unify with the element type.
    FallbackType,
    /// Error: a generic call's type arguments cannot be inferred from its arguments.
    FnTypeArgUnresolved,
    /// Error: an expression references an unbound identifier.
    UnresolvedName,
    /// Warning: a call's callee is neither a known builtin nor a user function.
    UnresolvedFunction,
    /// Warning: a known builtin is called with an argument shape it does not take.
    BuiltinArgShapeUnrecognized,
    /// Error: the shell-extract threshold option is out of range.
    ShellBadThreshold,
    /// Error: the field given to shell extraction has an empty axis grid.
    ShellNoVoxelGrid,
    /// Error: the medial-axis mask holds a voxel outside the SDF grid.
    ShellMedialMaskOob,
    /// Error: pruning the raw mid-surface mesh fails.
    ShellPruneFailed,
    /// Error: the mid-surface mesh's worst element falls below the quality threshold.
    ShellMeshQuality,
    /// Error or Warning: a body is too thick to solve as a thin shell.
    ShellTooThick,
    /// Error: the medial mask has no medial voxels.
    ShellNoMedial,
    /// Error: shell extraction has no body SDF to work from.
    ShellNoBodySdf,
    /// Error: the body SDF is present but is not a usable voxel grid.
    ShellMalformedVoxelGrid,
    /// Error: a shell-extract phase refuses an input an earlier phase produced.
    ShellPipelineInvariantViolated,
    /// Error: a stackup function receives an empty chain.
    StackupEmptyChain,
    /// Error: a stackup contributor is not a map of finite length scalars.
    StackupDimMismatch,
    /// Error: a stackup contributor's sign is neither +1 nor -1.
    StackupBadSign,
    /// Error: a stackup contributor's distribution is not a known Distribution variant.
    StackupBadDistribution,
    /// Error: monte_carlo_stackup receives a non-positive sample count.
    StackupBadSamples,
    /// Error: a multi-case solve receives no load cases.
    MultiLoadEmptyCases,
    /// Error: two load cases in one solve_load_cases call share a name.
    MultiLoadDuplicateCaseName,
    /// Error: a linear_combine weights map names a case the result lacks.
    MultiLoadUnknownCaseInWeights,
    /// Error: linear_combine combines cases solved on incompatible meshes.
    MultiLoadIncompatibleMeshes,
    /// Error: a linear_combine weights map is empty.
    MultiLoadEmptyWeights,
    /// Error: a collection sub carries an `at` placement clause.
    AtOnCollectionSub,
    /// Error: a dimensioned value is raised to an exponent that is no integer literal.
    NonIntegerExponentOnDimensioned,
    /// Error: a `%` expression has a non-Int operand.
    ModuloRequiresInt,
    /// Error: a body's inertia tensor is not positive semi-definite or cannot resolve.
    DynamicsInertiaNotPSD,
    /// Error: body_mass_props can resolve no density for a body.
    DynamicsNoDensity,
    /// Error: a body_mass_props call has the wrong number of arguments.
    DynamicsBodyMassPropsArity,
    /// Error: inverse_dynamics meets a body whose mass cannot resolve.
    DynamicsBodyMassUnresolved,
    /// Warning: center_of_mass falls back to a density-weighted centroid.
    SnapshotCenterOfMassDensityFallback,
    /// Error: a structure does not provide an associated function its trait requires.
    TraitFnNotSatisfied,
    /// Error: an associated function's signature differs from its trait's.
    TraitFnSignatureMismatch,
    /// Error: a trait-method call names a function the trait does not have.
    TraitMethodUnknown,
    /// Error: several overloads of a trait method match the argument types.
    AmbiguousCall,
    /// Error: a structure does not bind an associated type its trait requires.
    TraitAssocTypeNotBound,
    /// Error: two traits provide different associated types for one name.
    ConflictingTraitAssocType,
    /// Error: a qualified associated type is declared by several traits.
    AmbiguousAssocType,
    /// Error: a structure type annotation supplies the wrong number of type arguments.
    TypeArgArity,
    /// Error: a type argument does not satisfy its generic parameter's bound.
    TypeArgBound,
    /// Error: a pub parametric type alias's body names a non-pub type alias.
    NonPubAliasInPubAlias,
    /// Error: a type annotation applies type arguments to a trait.
    TypeArgOnTrait,
    /// Error: a dimensioned value's integer exponent overflows i8.
    ExponentOutOfRange,
    /// Error: a product or quotient's dimension exponent overflows.
    DimensionExponentOverflow,
    /// Error: a quantity literal or unit declaration names an unknown unit.
    UnknownUnit,
    /// Error: an affine unit appears inside a compound unit.
    AffineUnitInCompound,
    /// Error: a compound unit's exponent is out of range.
    UnitExponentOutOfRange,
    /// Error: a compound unit's dimension overflows.
    UnitDimensionOverflow,
    /// Error: `auto` is written in value position outside a binding site.
    AutoNotAtBindingSite,
    /// Warning: flexure surface stress exceeds material yield at the declared range.
    FlexureYielding,
    /// Warning: a flexure's declared range exceeds the PRB small-deflection bound.
    FlexurePrbOutOfRange,
    /// Info: flexures are constructed without a fatigue check.
    FlexureFatigueCheckMissing,
    /// Error: a flexure's geometry is degenerate.
    FlexureGeometryInvalid,
    /// Warning: flexure_compliance is called on a value that is not a flexure joint.
    FlexureNonJointArg,
    /// Error: unweighted objectives pull opposite ways on distinct expressions.
    ObjectiveConflict,
    /// Error: an objective's terms carry different dimensions.
    ObjectiveDimensionIncoherent,
    /// Error: every value an objective reads is a cell that can never be auto.
    ObjectiveInert,
    /// Error: an objective reaches an auto, yet no solver component consumed it.
    ObjectiveUnconsumed,
    /// Warning: a later scope reads an auto cell of a scope already resolved bottom-up.
    ScopeCoupling,
    /// Warning: coupled scopes are resolved bottom-up, approximately, without a merge.
    CouplingApproximated,
    /// Warning: an objective-less structure could inherit several objectives.
    ObjectiveInheritAmbiguous,
    /// Warning: a declared buckling option is not honored by the solver.
    BucklingOptionUnsupported,
    /// Warning: the eigensolve returns fewer modes than requested or unverified pairs.
    ModalConvergence,
    /// Warning: a modal solve finds a near-zero rigid-body mode.
    ModalRigidBodyMode,
    /// Error: a singular free stiffness above the dense ceiling yields no modes.
    ModalNoModesComputed,
    /// Warning: a solved modal frequency is not finite.
    ModalNonFiniteFrequency,
    /// Error: the material carries no positive density for a mass matrix.
    ModalNoMassMatrix,
    /// Error: material damping meets a material with no usable loss factor.
    ModalDampingMaterialNotDamped,
    /// Warning: a modal damping descriptor is one the FEA path does not implement.
    ModalDampingUnsupportedDescriptor,
    /// Warning: a material damping extra descriptor cannot be honoured.
    ModalDampingUnsupportedExtra,
    /// Info: names how a pinned support on a beam end face was realized.
    ModalPinnedFaceRealization,
    /// Error: a transient's forcing time-history carries no sources.
    TransientForcingMissing,
    /// Error: a transient's modal result input is Undef.
    TransientModalResultMissing,
    /// Error: a transient's time grid has a non-positive step or ends before it starts.
    TransientTimeGridDegenerate,
    /// Error: a mechanism modal analysis meets a body with no usable mass.
    MechanismModalNoMass,
    /// Error: a mechanism modal analysis meets a mechanism with loop closures.
    MechanismModalClosedChain,
    /// Warning: a rotational spring rate is treated as rigid in mechanism modal analysis.
    MechanismModalRotationalDOF,
    /// Warning: a spring rate has a dimension mechanism modal analysis cannot use.
    MechanismModalUnexpectedSpringDim,
    /// Warning: lumped mechanism frequencies of a multi-DOF model are estimates.
    MechanismModalUncoupledEstimate,
    /// Warning: the mechanism eigensolve returns fewer eigenvalues than DOFs.
    MechanismModalEigenUnderConverged,
    /// Warning: a mechanism modal analysis finds a near-zero rigid-body mode.
    MechanismModalRigidBodyMode,
    /// Warning: a mechanism modal damping descriptor is unsupported, so damping is 0.
    MechanismModalUnsupportedDamping,
    /// Info: the requested mode count is below the computed mechanism mode count.
    MechanismModalNModesTruncated,
    /// Error: a declared option is not honored by the trampoline it reaches.
    ParamNotHonored,
    /// Warning: a joint's constrained-DOF stiffness is set, but nothing reads it yet.
    JointComplianceNotHonored,
    /// Warning: a declared option has no effect on the trampoline it reaches.
    ParamNotApplicable,
    /// Warning: a shifted modal solve skipped modes nearer zero than its window.
    ShiftSkippedModes,
    /// Error: a modal shift lies on an eigenvalue, so the shifted pencil is singular.
    ShiftAtEigenvalue,
    /// Error: a first-mode helper is given a shifted result that skipped modes.
    FirstModeNotInShiftedResult,
    /// Error: a keyed sub repeats a member key.
    DuplicateMemberKey,
    /// Error: a determinacy intrinsic appears outside a purpose body's top level.
    DeterminacyIntrinsicScope,
    /// Error: a determinacy intrinsic is not given exactly one purpose parameter.
    DeterminacyIntrinsicArg,
    /// Error: evaluation finds a cycle among cells.
    EvalCycle,
    /// Error: a constraint or geometry consumer cannot resolve past an auto parameter.
    EvalUnresolved,
    /// Error: a GD&T callout puts a material modifier on an RFS-only characteristic.
    GdtIllegalModifier,
    /// Warning: a GD&T characteristic was removed in ASME Y14.5-2018.
    GdtRemoved2018,
    /// Error: a type has no datum projection of the requested name.
    DatumProjectionUnavailable,
    /// Error: a datum projection could be any of several members.
    DatumProjectionAmbiguous,
    /// Error: a relate member's type is not Relation.
    RelateExpectsRelation,
    /// Error: a tangent relation is given operands it has no tangency for.
    TangentOperandsUnsupported,
    /// Error: an assembly's auto-placed subs do not trace to ground.
    AssemblyGlobalFloat,
    /// Error: static verification proves a relation false.
    RelateStaticViolated,
    /// Warning: static verification cannot decide a relation.
    RelateStaticUnverifiable,
    /// Error: an argument or default does not match a structure-typed parameter.
    TypeNotConformingToStructureRef,
    /// Error: a constructor argument to a vector-typed parameter is not a vector.
    TypeNotConformingToVector,
    /// Error: a feature's datum projection cannot refine to a single datum.
    FeatureDatumAmbiguous,
    /// Warning: a feature's sub-shape has a surface or curve form with no analytic datum.
    DatumAttributeUnavailable,

    /// Error: an override-path op reads a member that awaits a realized world.
    AwaitingRealization,

    /// Error (an Undef cause, not a diagnostic): a member's receiver failed to realize.
    ReceiverRealizationFailed,

    // ── Geometric-joints diagnostics ──

    /// Error: a joint's declared free DOF does not match its body's geometric residual.
    JointDofMismatch,

    // ── FEA failure modes ──

    /// Warning: an FEA solve has no supports, so the root face is auto-clamped.
    FeaUnderConstrained,

    /// Error: degenerate elements make the FEA stiffness matrix singular.
    FeaSingularStiffness,

    /// Error: an elastic-static CG solve uses its iteration cap without converging.
    FeaCgCapExhausted,

    /// Info: names the linear solver one elastic-static mesh was solved with, and why.
    FeaLinearSolveStrategy,

    /// Error: part of the FEA body moves without resistance, so its stiffness is not positive definite.
    FeaStiffnessNotPositiveDefinite,

    /// Error: a requested direct solve predicts a factor above the engine's byte ceiling.
    FeaDirectFactorTooLarge,

    /// Error: a direct solve's true relative residual is above the requested tolerance.
    FeaDirectResidualAboveTolerance,

    /// Error: a linear solve could not reserve the memory it needs.
    FeaSolverOutOfMemory,

    /// Warning: the FEA model has no nonzero loads.
    FeaNoLoads,

    /// Error: a load selector targets an interior node, not a boundary face.
    FeaLoadOnInterior,

    /// Error: an FEA selector matches no geometry nodes.
    FeaSelectorNoMatch,

    /// Warning: the body's aspect ratio exceeds the thin-body threshold for solid elements.
    FeaThinBody,

    /// Warning: the shell route cannot honour a declared support.
    FeaShellSupportDropped,

    /// Warning: a pressure load's face is not a named face of the synthetic box.
    FeaPressureFaceUnresolved,

    /// Error: a point support's nearest mesh node is too far away.
    FeaPointOffBody,

    /// Error: point supports alone leave rigid-body modes free.
    FeaPointSupportsUnderRestrained,

    /// Error: a point support is declared on a solve forced onto the shell route.
    FeaPointTargetRequiresTet,

    /// Warning: point supports on a shell-classified body force the tet route.
    FeaPointTargetShellFallback,

    /// Warning: adaptive refinement is declined for a solve with point supports.
    FeaAdaptiveDeclinedPointTarget,

    /// Error: a coordinate target's placement fields cannot place it.
    FeaPointTargetFieldInvalid,

    /// Warning: a refined synthetic box would exceed the DOF ceiling and is coarsened.
    FeaSyntheticGridCapped,

    /// Info: reports where a coordinate target of a completed solve resolved.
    FeaPointTargetResolved,

    /// Info: peak stress includes the mesh-dependent singularity of a radius-0
    /// coordinate target.
    FeaPointSingularity,

    /// Error: two ambient defaults in one scope name the same type.
    DuplicateAmbientDefault,

    /// Error: an ambient default's value does not convert to its named type.
    AmbientDefaultTypeMismatch,

    /// Error: an op returns Undef although all its inputs are determined.
    OpContractViolation,

    /// Error: generate receives a negative count.
    GenerateNegativeCount,

    /// Error: a member accessed on a type parameter is not in its bound.
    TypeParamMemberNotInBound,

    /// Warning: a user declaration takes a name the builtin type resolver owns.
    ReservedTypeName,

    /// Error: a relational operator gets an operand type it cannot compare.
    CmpOperandKind,
    /// Error: a logical operator gets a non-Bool operand.
    LogicalOperandNotBool,
    /// Error: an arithmetic operator gets an operand type it cannot combine.
    ArithOperandKind,
    /// Error: an aggregation member is called on a receiver of the wrong kind.
    AggregationReceiverNotCollection,
    /// Error: a structure has no member of the accessed name.
    StructureMemberNotFound,

    /// Warning: a node lacking the progressive trait writes an intermediate result.
    ProgressiveInvariantViolated,

    /// Info: a swept body is meshed as hex/wedge elements.
    HexWedgePromoted,

    /// Info (Error under require_hex_wedge): finishing ops force a tet fall-back.
    HexWedgePhaseAFinishingOps,

    /// Info (Error under require_hex_wedge): an invalid sweep forces a tet fall-back.
    HexWedgeInvalidSweepGeometry,

    /// Info (Error under require_hex_wedge): a 2-D profile mesh failure forces tets.
    HexWedge2dMeshFailure,

    /// Info: the force_tet flag suppresses hex/wedge promotion.
    HexWedgeForceTet,
    /// Error: an empty literal leaves a generic call's type parameter undetermined.
    TypeUndetermined,

    // ── Priv-member visibility diagnostics ──

    /// Error: a dot access from outside reaches a priv member of a structure.
    PrivMemberAccess,

    /// Error: a let or constraint member carries the priv keyword.
    PrivRedundant,

    /// Warning: an objective in a sub's specialization body is dropped.
    SubbodyObjectiveIgnored,
    /// Warning: a named color is neither a hex string nor a RAL Classic key.
    UnknownColorName,
    /// Info: no PrusaSlicer binary is available for FDM slicing.
    FdmSlicerUnavailable,
    /// Warning: the FDM slice fails or yields no usable toolpath.
    FdmSliceFailed,
    /// Warning: an objective solve returns a result not proven optimal.
    SolverOptimalityUnproven,
    /// Warning: an auto parameter is touched by no constraint.
    Underdetermined,
    /// Info: a robustness floor is applied to a cost-minimising template.
    RobustnessFloorApplied,
    /// Error: the robustness floor added for a cost objective makes the solve infeasible.
    RobustnessFloorInfeasible,
    /// Error: cost_robustness_tradeoff's first argument is not Money-dimensioned.
    CostTradeoffNonMoneyArg,
    /// Error: cost_robustness_tradeoff's lambda argument is invalid.
    CostTradeoffInvalidLambda,
    /// Error: a brace-form variant construction omits a declared field.
    VariantMissingField,
    /// Error: a brace-form variant construction names a field the variant lacks.
    VariantUnknownField,
    /// Error: a variant construction's field value has the wrong type.
    VariantPayloadType,
    /// Error: a brace-form variant construction supplies one field twice.
    VariantDuplicateField,
    /// Error: a variant construction names a variant the annotated enum lacks.
    VariantNotInAnnotatedEnum,
    /// Error: a brace-form match pattern binds a field the variant lacks.
    PatternUnknownField,
    /// Error: a brace-form match pattern omits a field of the variant.
    PatternMissingField,

    /// Error: an annotation argument fails to evaluate at materialization.
    AnnotationEvalFailed,
    /// Warning: a bare marker annotation is written with arguments, which are ignored.
    AnnotationArgsIgnored,
    /// Error: payload inference binds a generic enum's type parameter two ways.
    EnumTypeArgConflict,

    /// Error: an expression nests deeper than the compiler's depth cap.
    ExpressionNestingTooDeep,
    /// Error (Warning at two legacy readers): an argument has the wrong dimension.
    DimensionedArgRejected,
    /// Error: a zero, tiny or non-finite vector is used as a direction.
    DegenerateDirection,
    /// Error: an export refuses a geometry whose representation bound is unenforced.
    RepresentationBoundUnenforcedOnExport,
    /// Warning: cached evaluation meets guarded groups and falls back.
    EvalCachedGuardedGroupsFallback,
    /// Error or Warning: a compute node has no registered trampoline.
    NoRegisteredComputeTrampoline,
    /// Error: a load's kind is undeclared or unsupported by its solver path.
    FeaLoadKindUnsupported,
    /// Error: a compute trampoline's stdlib input fails to decode.
    ComputeInputMalformed,
    /// Error: a chain element has no port, or several, usable in the needed direction.
    ChainPortNotUnique,
    /// Error: a chain element names a whole collection, not one occurrence.
    ChainElementNotAnOccurrence,
    /// Error: a connect endpoint names a whole collection, not one occurrence.
    ConnectEndpointNotAnOccurrence,
    /// Error: a connect's frame alignment is proven undefined on every run.
    ConstraintInert,
    /// Error: a geometry list exceeds the element cap.
    GeometryListTooManyElements,
    /// Error: a generated geometry list's count is not a non-negative Int literal.
    GeometryListNonLiteralCount,
    /// Error: a list literal mixes geometry and non-geometry elements.
    GeometryListMixedElements,
    /// Error: a geometry fold's sole list argument unrolls to zero elements.
    GeometryListFoldEmpty,
    /// Error: a geometry fold's sole argument is a collection but no geometry list.
    GeometryListFoldArgNotGeometry,
    /// Error: a geometry list is passed to a fold alongside other arguments.
    GeometryListFoldMixedArgs,
    /// Error: an operand in a geometry position is not geometry.
    GeometryOperandNotGeometry,
    /// Error: an operand in a geometry position has no static type and did not lower.
    GeometryOperandUntyped,
    /// Error: a geometry-typed operand has no geometry-position lowering.
    GeometryOperandUnsupported,
    /// Error: an imported module fails to parse.
    ImportedModuleParseError,
    /// Error: a free fn uses a module-local structure declared below it.
    StructureDeclaredAfterFunction,
    /// Error: a call omits a defaulted argument whose default is not compiled yet.
    FnDefaultNotYetAvailable,
    /// Error: an internal compiler error left a fn's per-declaration records misaligned.
    FnDeclTablesMisaligned,
    /// Warning: a compile with no file anchor contains imports.
    ImportRequiresFileBackedBuffer,
    /// Error: a TOTS-arm profile joint has no actuator limit bounding it.
    TotsJointUncovered,
    /// Error: a sub names a structure that does not exist.
    UnknownSubStructure,
    /// Error: a module declaration names a path other than its location's.
    ModulePathMismatch,
    /// Warning: a module has no top-of-file module declaration.
    ModuleDeclMissing,
    /// Error: a compile needs the environment of a module it does not have.
    ForeignModuleUnavailable,
    /// Error: two files of one program compile as the same module path.
    ModulePathClaimedTwice,
    /// Error: `==` or `!=` compares values of two different enum types.
    DifferentEnumTypesCompared,
    /// Error: a source applies a purpose, which this engine does not check.
    PurposeApplicationNeedsNewEngine,
    /// Error: a forall block over a set is not elaborated by this engine.
    ForallBlockOverSetNeedsNewEngine,
    /// Error: a forall block over a list value is not elaborated by this engine.
    ForallBlockOverListValueNeedsNewEngine,
    /// Error: a minimize or maximize is written inside a purpose's body.
    ObjectiveInPurpose,
    /// Error: an auto is written inside a purpose's body.
    AutoInPurpose,
    /// Error: a purpose declares a parameter of kind Constraint or Field.
    PurposeParameterKindRefused,
    /// Error: a purpose's subject argument does not name an instance.
    PurposeSubjectNotAnInstance,
    /// Error: a purpose line is written in a sub's braces, a purpose body or a trait.
    PurposeApplicationMisplaced,
    /// Error: a purpose line names no purpose in scope.
    UnknownPurpose,
    /// Error: a purpose line gives no argument for a parameter without a default.
    PurposeArgumentMissing,
    /// Error: a purpose line gives an argument the purpose has no parameter for.
    PurposeArgumentUnknown,
    /// Error: an end of a connect is not a place.
    ConnectEndNotAPlace,
    /// Error: a connect end in a sub's braces is reached through self.
    ConnectEndOutsideDeclarer,
    /// Error: an end of a connect names a place that is not a port.
    ConnectEndNotAPort,
    /// Error: a guard's condition reads the member it guards.
    GuardReadsGuardedMember,
    /// Error: an unguarded single sub reaches its declarer through sub edges.
    RecursiveSubWithoutGuard,
    /// Error: one name is declared as different kinds of member under different guards.
    OneNameDifferentMemberKinds,
    /// Error: one name is declared twice in the same context.
    OneNameDeclaredTwiceInOneContext,
    /// Error: a collection's count reads the collection's own elements.
    CollectionCountReadsOwnElements,
    /// Error: an auto is written where it is not evaluated exactly once.
    AutoNotEvaluatedOnce,
    /// Error: an auto is written as a let or constructor argument in a sub's braces.
    AutoInSubBraces,
    /// Error: a fn, meta, declaring match or sketch is written in a sub's braces.
    MemberFormForbiddenInBraces,
    /// Error: a let in a sub's braces is read from outside those braces.
    BracesLetReadFromOutside,
    /// Error: a let in a sub's braces repeats a member name of the sub's definition.
    BracesLetRepeatsDefinitionMember,
    /// Error: a let that is not pub is read from another definition's text.
    PrivateLetReadFromAnotherDefinition,
    /// Error: no count constraint gives a collection's count.
    CollectionCountHasNoSource,
    /// Error: several count constraints give one collection's count.
    CollectionCountHasSeveralSources,
    /// Error: a let bound to auto has no declared type.
    UntypedAutoLet,
    /// Error: a whole-handle geometry query is written inline and not hoisted.
    InlineGeometryQueryNotHoisted,
    /// Error: a structure or occurrence definition repeats an earlier name in its module.
    DuplicateDefinition,
    /// Error: a constraint's expression is not typed Bool.
    ConstraintExpressionNotBool,
    /// Error: `auto(free)` is written for a value.
    FreeAutoOnValue,
    /// Error: an objective calls cost_robustness_tradeoff, which is not accepted.
    CostRobustnessTradeoffNotAccepted,
    /// Error: a sub's argument names no parameter of its definition.
    SubArgumentNamesNoParameter,
    /// Error: a hop of a path argument names no member of the definition it
    /// is looked for in.
    PathHopNamesNoMember,
    /// Error: a hop of a path argument names a member that is not a single
    /// sub: a `let`, a parameter, a port or another form.
    PathHopNotASingleSub,
    /// Error: a hop of a path argument names a `priv` sub.
    PathHopPrivateSub,
    /// Error: a hop of a path argument names a list or keyed collection,
    /// which is not accepted yet.
    PathHopCollectionNotAccepted,
    /// Error: the last name of a path argument is a `let`, which cannot be
    /// set from outside.
    PathLastNameIsLet,
    /// Warning: one braces body assigns one target twice, unguarded; the
    /// first holds.
    RepeatedBracesAssignment,
    /// Error: an objective reads directly only unknowns decided below it, and
    /// has nothing it can choose.
    ObjectiveCanChooseNothing,
    /// Warning: an objective that has something to choose also reads directly
    /// an unknown decided below it.
    ObjectiveReadsUnknownDecidedBelow,
    /// Info: a violated or undetermined constraint reads directly an unknown
    /// decided below it.
    ConstraintReadsUnknownDecidedBelow,
    /// Error: a parse error with no more specific kind.
    ParseSyntaxError,
    /// Error: the grammar joined a member-list line onto the previous member.
    MemberContinuationAmbiguity,
    /// Error: a syntax fault no lowering error touched.
    UnattributedParseFault,
    /// Error: a mesh request's estimated element count exceeds its budget.
    MeshBudgetExceeded,
    /// Error: a user-function call's callee is not in the evaluated function table.
    UnboundCallee,
    /// Error: a trajectory mode's joint participation does not have one entry per mechanism DOF.
    ModalParticipationMismatch,
    /// Error: an index, map key or tensor component is not in the collection it reads.
    IndexOutOfRange,
}

impl DiagnosticCode {
    /// The mnemonic bridge: the ONE home of the PRD-prose mnemonics, each
    /// mapped to its typed code (spec-conformance ι). Variant docs do not
    /// repeat them.
    ///
    /// Rows are grouped per code, primary spelling first. A code may carry
    /// several rows, such as `ShellTooThick`'s severity-dependent `E_`/`W_`
    /// pair, but a mnemonic names exactly one code, as
    /// `tests/diagnostic_mnemonic_bridge.rs` pins. A row is written by hand,
    /// not derived from its code's name, and a code with no mnemonic has no
    /// row. A new variant that has a mnemonic adds its row here.
    pub const MNEMONICS: &'static [(DiagnosticCode, &'static str)] = &[
        (
            DiagnosticCode::ShadowedNameTraitObligation,
            "E_SHADOWED_NAME_TRAIT_OBLIGATION",
        ),
        (DiagnosticCode::GeometryUnbounded, "E_GEOMETRY_UNBOUNDED"),
        (DiagnosticCode::EmptyEdgeSelection, "E_EMPTY_SELECTION"),
        (DiagnosticCode::SolverInfeasible, "E_SOLVER_INFEASIBLE"),
        (
            DiagnosticCode::SolverBudgetExhausted,
            "E_SOLVER_BUDGET_EXHAUSTED",
        ),
        (
            DiagnosticCode::ConstraintArgTypeMismatch,
            "E_CONSTRAINT_ARG_TYPE",
        ),
        (DiagnosticCode::FieldImportFailed, "E_FIELD_IMPORT_FAILED"),
        (DiagnosticCode::FieldOutOfBounds, "W_FIELD_OUT_OF_BOUNDS"),
        (
            DiagnosticCode::FieldSampledInvalidConfig,
            "W_FIELD_SAMPLED_INVALID_CONFIG",
        ),
        (
            DiagnosticCode::FieldSamplesNotGrid,
            "E_FIELD_SAMPLES_NOT_GRID",
        ),
        (
            DiagnosticCode::FieldCodomainMismatch,
            "E_FIELD_CODOMAIN_MISMATCH",
        ),
        (
            DiagnosticCode::FnParamDefaultTypeMismatch,
            "E_FN_PARAM_DEFAULT_TYPE_MISMATCH",
        ),
        (
            DiagnosticCode::FnReturnTypeMismatch,
            "E_FN_RETURN_TYPE_MISMATCH",
        ),
        (
            DiagnosticCode::FnReturnTypeUnannotated,
            "E_FN_RETURN_TYPE_UNANNOTATED",
        ),
        (
            DiagnosticCode::ParamDefaultTypeMismatch,
            "E_PARAM_DEFAULT_TYPE_MISMATCH",
        ),
        (
            DiagnosticCode::CollectionLiteralKindMismatch,
            "E_COLLECTION_LITERAL_KIND_MISMATCH",
        ),
        (
            DiagnosticCode::LetAnnotationTypeMismatch,
            "E_LET_ANNOTATION_TYPE_MISMATCH",
        ),
        (
            DiagnosticCode::InterpolationDeferred,
            "W_INTERPOLATION_DEFERRED",
        ),
        (
            DiagnosticCode::InterpMethodUnsupported,
            "E_INTERP_METHOD_UNSUPPORTED",
        ),
        (DiagnosticCode::BareScalarType, "E_BARE_SCALAR"),
        (DiagnosticCode::Shadowing, "W_SHADOW"),
        (DiagnosticCode::StdlibNameShadowed, "W_STDLIB_NAME_SHADOWED"),
        (
            DiagnosticCode::StdNameNotImported,
            "E_STD_NAME_NOT_IMPORTED",
        ),
        (DiagnosticCode::UnknownStdModule, "E_UNKNOWN_STD_MODULE"),
        (DiagnosticCode::BareStdImport, "E_BARE_STD_IMPORT"),
        (
            DiagnosticCode::DefinitionCollision,
            "W_DEFINITION_COLLISION",
        ),
        (
            DiagnosticCode::DuplicateProgramField,
            "E_DUPLICATE_PROGRAM_FIELD",
        ),
        (DiagnosticCode::TraitUserAsserted, "W_TRAIT_USER_ASSERTED"),
        (DiagnosticCode::TopologyTagStale, "W_TOPOLOGY_TAG_STALE"),
        (
            DiagnosticCode::SelectorKindMismatch,
            "E_SELECTOR_KIND_MISMATCH",
        ),
        (DiagnosticCode::NoMatchingOverload, "E_NO_MATCHING_OVERLOAD"),
        (DiagnosticCode::ArgTypeMismatch, "E_ARG_TYPE_MISMATCH"),
        (DiagnosticCode::CtorUnknownField, "E_CTOR_UNKNOWN_FIELD"),
        (DiagnosticCode::CtorArity, "E_CTOR_ARITY"),
        (
            DiagnosticCode::TopologyAttributeStale,
            "W_TOPOLOGY_ATTRIBUTE_STALE",
        ),
        (
            DiagnosticCode::TopologyAttributeAmbiguousAfterSplit,
            "W_TOPOLOGY_ATTRIBUTE_AMBIGUOUS_AFTER_SPLIT",
        ),
        (
            DiagnosticCode::TopologyAttributeLocalIndexReassigned,
            "W_TOPOLOGY_ATTRIBUTE_LOCAL_INDEX_REASSIGNED",
        ),
        (
            DiagnosticCode::TopologyCorrespondenceDropped,
            "W_TOPOLOGY_CORRESPONDENCE_DROPPED",
        ),
        (
            DiagnosticCode::SpecializationForbiddenDecl,
            "E_SPECIALIZATION_FORBIDDEN_DECL",
        ),
        (
            DiagnosticCode::AutoTypeParamPoolOverflow,
            "E_AUTO_TYPE_PARAM_POOL_OVERFLOW",
        ),
        (
            DiagnosticCode::AutoTypeParamNoCandidate,
            "E_AUTO_TYPE_PARAM_NO_CANDIDATE",
        ),
        (
            DiagnosticCode::AutoTypeParamAmbiguous,
            "E_AUTO_TYPE_PARAM_AMBIGUOUS",
        ),
        (
            DiagnosticCode::AutoTypeParamNonUnique,
            "W_AUTO_TYPE_PARAM_NON_UNIQUE",
        ),
        (
            DiagnosticCode::AutoTypeParamDepthBoundExceeded,
            "W_AUTO_TYPE_PARAM_DEPTH_BOUND_EXCEEDED",
        ),
        (
            DiagnosticCode::AutoTypeParamCrossProductSizeExceeded,
            "W_AUTO_TYPE_PARAM_CROSS_PRODUCT_SIZE_EXCEEDED",
        ),
        (
            DiagnosticCode::AutoTypeParamBoundedInfeasible,
            "E_AUTO_TYPE_PARAM_BOUNDED_INFEASIBLE",
        ),
        (
            DiagnosticCode::AutoTypeParamCandidateNotConstructible,
            "E_AUTO_TYPE_PARAM_CANDIDATE_NOT_CONSTRUCTIBLE",
        ),
        (
            DiagnosticCode::AutoTypeParamConstraintUnevaluated,
            "W_AUTO_TYPE_PARAM_CONSTRAINT_UNEVALUATED",
        ),
        (
            DiagnosticCode::KinematicClosedChain,
            "E_KINEMATIC_CLOSED_CHAIN",
        ),
        (
            DiagnosticCode::MechanismDuplicateSolid,
            "E_MECHANISM_DUPLICATE_SOLID",
        ),
        (
            DiagnosticCode::MechanismWorldParentedClosure,
            "E_MECHANISM_WORLD_PARENTED_CLOSURE",
        ),
        (
            DiagnosticCode::MechanismNonDrivingJoint,
            "E_MECHANISM_NONDRIVING_JOINT",
        ),
        (
            DiagnosticCode::KinematicSingularity,
            "W_KINEMATIC_SINGULARITY",
        ),
        (
            DiagnosticCode::KinematicOverconstrained,
            "E_KINEMATIC_OVERCONSTRAINED",
        ),
        (
            DiagnosticCode::KinematicUnderconstrained,
            "W_KINEMATIC_UNDERCONSTRAINED",
        ),
        (
            DiagnosticCode::ImportedTolerancePromiseInsufficient,
            "W_IMPORTED_TOLERANCE_INSUFFICIENT",
        ),
        (
            DiagnosticCode::InputTolerancePromiseIsZero,
            "W_INPUT_TOLERANCE_PROMISE_IS_ZERO",
        ),
        (
            DiagnosticCode::LongChainRealization,
            "W_LONG_CHAIN_REALIZATION",
        ),
        (DiagnosticCode::NoKernelChain, "E_NO_KERNEL_CHAIN"),
        (
            DiagnosticCode::KernelPragmaUnsatisfiable,
            "W_KERNEL_PRAGMA_UNSATISFIABLE",
        ),
        (
            DiagnosticCode::PinnedKernelMissing,
            "E_PINNED_KERNEL_MISSING",
        ),
        (
            DiagnosticCode::UnpinnedKernelLoaded,
            "W_UNPINNED_KERNEL_LOADED",
        ),
        (
            DiagnosticCode::KernelVersionMismatch,
            "E_KERNEL_VERSION_MISMATCH",
        ),
        (
            DiagnosticCode::QueryNotSupportedOnRepr,
            "E_QUERY_NOT_SUPPORTED_ON_REPR",
        ),
        (DiagnosticCode::UnresolvedType, "E_UNRESOLVED_TYPE"),
        (
            DiagnosticCode::FnUnknownTypeParam,
            "E_FN_UNKNOWN_TYPE_PARAM",
        ),
        (
            DiagnosticCode::EnumUnknownTypeParam,
            "E_ENUM_UNKNOWN_TYPE_PARAM",
        ),
        (DiagnosticCode::DimParamKind, "E_DIM_PARAM_KIND"),
        (DiagnosticCode::DimParamCompound, "E_DIM_PARAM_COMPOUND"),
        (DiagnosticCode::FnTypeArgConflict, "E_FN_TYPE_ARG_CONFLICT"),
        (DiagnosticCode::FallbackType, "E_FALLBACK_TYPE"),
        (
            DiagnosticCode::FnTypeArgUnresolved,
            "E_FN_TYPE_ARG_UNRESOLVED",
        ),
        (DiagnosticCode::UnresolvedName, "E_UNRESOLVED_NAME"),
        (DiagnosticCode::UnresolvedFunction, "W_UNRESOLVED_FUNCTION"),
        (
            DiagnosticCode::BuiltinArgShapeUnrecognized,
            "W_BUILTIN_ARG_SHAPE",
        ),
        (DiagnosticCode::ShellBadThreshold, "E_SHELL_BAD_THRESHOLD"),
        (DiagnosticCode::ShellNoVoxelGrid, "E_SHELL_NO_VOXEL_GRID"),
        (
            DiagnosticCode::ShellMedialMaskOob,
            "E_SHELL_MEDIAL_MASK_OOB",
        ),
        (DiagnosticCode::ShellPruneFailed, "E_SHELL_PRUNE_FAILED"),
        (DiagnosticCode::ShellMeshQuality, "E_SHELL_MESH_QUALITY"),
        (DiagnosticCode::ShellTooThick, "E_SHELL_TOO_THICK"),
        (DiagnosticCode::ShellTooThick, "W_SHELL_TOO_THICK"),
        (DiagnosticCode::ShellNoMedial, "E_SHELL_NO_MEDIAL"),
        (DiagnosticCode::ShellNoBodySdf, "E_SHELL_NO_BODY_SDF"),
        (
            DiagnosticCode::ShellMalformedVoxelGrid,
            "E_SHELL_MALFORMED_VOXEL_GRID",
        ),
        (
            DiagnosticCode::ShellPipelineInvariantViolated,
            "E_SHELL_PIPELINE_INVARIANT_VIOLATED",
        ),
        (DiagnosticCode::AtOnCollectionSub, "E_AT_ON_COLLECTION_SUB"),
        (
            DiagnosticCode::NonIntegerExponentOnDimensioned,
            "E_NONINT_EXP_ON_DIMENSIONED",
        ),
        (DiagnosticCode::ModuloRequiresInt, "E_MODULO_REQUIRES_INT"),
        (
            DiagnosticCode::TraitFnNotSatisfied,
            "E_TRAIT_FN_NOT_SATISFIED",
        ),
        (
            DiagnosticCode::TraitFnSignatureMismatch,
            "E_TRAIT_FN_SIGNATURE_MISMATCH",
        ),
        (DiagnosticCode::TraitMethodUnknown, "E_TRAIT_METHOD_UNKNOWN"),
        (DiagnosticCode::AmbiguousCall, "E_AMBIGUOUS_CALL"),
        (
            DiagnosticCode::TraitAssocTypeNotBound,
            "E_TRAIT_ASSOC_TYPE_NOT_BOUND",
        ),
        (
            DiagnosticCode::ConflictingTraitAssocType,
            "E_CONFLICTING_TRAIT_ASSOC_TYPE",
        ),
        (DiagnosticCode::AmbiguousAssocType, "E_AMBIGUOUS_ASSOC_TYPE"),
        (DiagnosticCode::TypeArgArity, "E_TYPE_ARG_ARITY"),
        (DiagnosticCode::TypeArgBound, "E_TYPE_ARG_BOUND"),
        (DiagnosticCode::TypeArgOnTrait, "E_TYPE_ARG_ON_TRAIT"),
        (
            DiagnosticCode::ExponentOutOfRange,
            "E_EXPONENT_OUT_OF_RANGE",
        ),
        (
            DiagnosticCode::DimensionExponentOverflow,
            "E_DIMENSION_EXPONENT_OVERFLOW",
        ),
        (DiagnosticCode::UnknownUnit, "E_UNKNOWN_UNIT"),
        (
            DiagnosticCode::AffineUnitInCompound,
            "E_AFFINE_UNIT_IN_COMPOUND",
        ),
        (
            DiagnosticCode::UnitExponentOutOfRange,
            "E_UNIT_EXPONENT_OUT_OF_RANGE",
        ),
        (
            DiagnosticCode::UnitDimensionOverflow,
            "E_UNIT_DIMENSION_OVERFLOW",
        ),
        (
            DiagnosticCode::AutoNotAtBindingSite,
            "E_AUTO_NOT_AT_BINDING_SITE",
        ),
        (DiagnosticCode::FlexureYielding, "W_FLEXURE_YIELDING"),
        (
            DiagnosticCode::FlexurePrbOutOfRange,
            "W_FLEXURE_PRB_OUT_OF_RANGE",
        ),
        (
            DiagnosticCode::FlexureFatigueCheckMissing,
            "W_FLEXURE_FATIGUE_CHECK_MISSING",
        ),
        (
            DiagnosticCode::FlexureGeometryInvalid,
            "E_FLEXURE_GEOMETRY_INVALID",
        ),
        (
            DiagnosticCode::FlexureNonJointArg,
            "W_FLEXURE_NON_JOINT_ARG",
        ),
        (DiagnosticCode::ObjectiveConflict, "E_OBJECTIVE_CONFLICT"),
        (
            DiagnosticCode::ObjectiveDimensionIncoherent,
            "E_OBJECTIVE_MIXED_DIMENSION",
        ),
        (DiagnosticCode::ObjectiveInert, "E_OBJECTIVE_INERT"),
        (
            DiagnosticCode::ObjectiveUnconsumed,
            "E_OBJECTIVE_UNCONSUMED",
        ),
        (DiagnosticCode::ScopeCoupling, "W_SCOPE_COUPLING"),
        (
            DiagnosticCode::CouplingApproximated,
            "W_COUPLING_APPROXIMATED",
        ),
        (
            DiagnosticCode::ObjectiveInheritAmbiguous,
            "W_OBJECTIVE_INHERIT_AMBIGUOUS",
        ),
        (DiagnosticCode::ParamNotHonored, "E_PARAM_NOT_HONORED"),
        (DiagnosticCode::ParamNotApplicable, "W_PARAM_NOT_APPLICABLE"),
        (DiagnosticCode::DuplicateMemberKey, "E_DUP_MEMBER_KEY"),
        (
            DiagnosticCode::DeterminacyIntrinsicScope,
            "E_DETERMINACY_INTRINSIC_SCOPE",
        ),
        (
            DiagnosticCode::DeterminacyIntrinsicArg,
            "E_DETERMINACY_INTRINSIC_ARG",
        ),
        (DiagnosticCode::EvalCycle, "E_EVAL_CYCLE"),
        (DiagnosticCode::EvalUnresolved, "E_EVAL_UNRESOLVED"),
        (
            DiagnosticCode::DatumProjectionUnavailable,
            "E_DATUM_PROJECTION_UNAVAILABLE",
        ),
        (
            DiagnosticCode::DatumProjectionAmbiguous,
            "E_DATUM_PROJECTION_AMBIGUOUS",
        ),
        (
            DiagnosticCode::RelateExpectsRelation,
            "E_RELATE_EXPECTS_RELATION",
        ),
        (
            DiagnosticCode::TangentOperandsUnsupported,
            "E_TANGENT_OPERANDS_UNSUPPORTED",
        ),
        (
            DiagnosticCode::AssemblyGlobalFloat,
            "E_ASSEMBLY_GLOBAL_FLOAT",
        ),
        (
            DiagnosticCode::RelateStaticViolated,
            "E_RELATE_STATIC_VIOLATED",
        ),
        (
            DiagnosticCode::RelateStaticUnverifiable,
            "W_RELATE_STATIC_UNVERIFIABLE",
        ),
        (
            DiagnosticCode::FeatureDatumAmbiguous,
            "E_FEATURE_DATUM_AMBIGUOUS",
        ),
        (
            DiagnosticCode::DatumAttributeUnavailable,
            "W_DATUM_ATTRIBUTE_UNAVAILABLE",
        ),
        (DiagnosticCode::JointDofMismatch, "E_JOINT_DOF_MISMATCH"),
        (
            DiagnosticCode::FeaUnderConstrained,
            "W_FEA_UNDER_CONSTRAINED",
        ),
        (
            DiagnosticCode::FeaSingularStiffness,
            "E_FEA_SINGULAR_STIFFNESS",
        ),
        (DiagnosticCode::FeaCgCapExhausted, "E_FEA_CG_CAP_EXHAUSTED"),
        (
            DiagnosticCode::FeaStiffnessNotPositiveDefinite,
            "E_FEA_STIFFNESS_NOT_POSITIVE_DEFINITE",
        ),
        (
            DiagnosticCode::FeaDirectFactorTooLarge,
            "E_FEA_DIRECT_FACTOR_TOO_LARGE",
        ),
        (
            DiagnosticCode::FeaDirectResidualAboveTolerance,
            "E_FEA_DIRECT_RESIDUAL_ABOVE_TOLERANCE",
        ),
        (
            DiagnosticCode::FeaSolverOutOfMemory,
            "E_FEA_SOLVER_OUT_OF_MEMORY",
        ),
        (DiagnosticCode::FeaNoLoads, "W_FEA_NO_LOADS"),
        (DiagnosticCode::FeaLoadOnInterior, "E_FEA_LOAD_ON_INTERIOR"),
        (
            DiagnosticCode::FeaSelectorNoMatch,
            "E_FEA_SELECTOR_NO_MATCH",
        ),
        (DiagnosticCode::FeaThinBody, "W_FEA_THIN_BODY"),
        (
            DiagnosticCode::FeaShellSupportDropped,
            "W_FEA_SHELL_SUPPORT_DROPPED",
        ),
        (
            DiagnosticCode::FeaPressureFaceUnresolved,
            "W_FEA_PRESSURE_FACE_UNRESOLVED",
        ),
        (DiagnosticCode::FeaPointOffBody, "E_FEA_POINT_OFF_BODY"),
        (
            DiagnosticCode::FeaPointSupportsUnderRestrained,
            "E_FEA_POINT_SUPPORTS_UNDER_RESTRAINED",
        ),
        (
            DiagnosticCode::FeaPointTargetRequiresTet,
            "E_FEA_POINT_TARGET_REQUIRES_TET",
        ),
        (
            DiagnosticCode::FeaPointTargetShellFallback,
            "W_FEA_POINT_TARGET_SHELL_FALLBACK",
        ),
        (
            DiagnosticCode::FeaAdaptiveDeclinedPointTarget,
            "W_FEA_ADAPTIVE_DECLINED_POINT_TARGET",
        ),
        (
            DiagnosticCode::FeaPointTargetFieldInvalid,
            "E_FEA_POINT_TARGET_FIELD_INVALID",
        ),
        (
            DiagnosticCode::FeaSyntheticGridCapped,
            "W_FEA_SYNTHETIC_GRID_CAPPED",
        ),
        (
            DiagnosticCode::DuplicateAmbientDefault,
            "E_DUP_AMBIENT_DEFAULT",
        ),
        (
            DiagnosticCode::AmbientDefaultTypeMismatch,
            "E_AMBIENT_DEFAULT_TYPE_MISMATCH",
        ),
        (DiagnosticCode::OpContractViolation, "E_OP_CONTRACT"),
        (
            DiagnosticCode::GenerateNegativeCount,
            "E_GENERATE_NEGATIVE_COUNT",
        ),
        (
            DiagnosticCode::TypeParamMemberNotInBound,
            "E_TYPE_PARAM_MEMBER_NOT_IN_BOUND",
        ),
        (DiagnosticCode::ReservedTypeName, "W_RESERVED_TYPE_NAME"),
        (
            DiagnosticCode::AggregationReceiverNotCollection,
            "E_AGGREGATION_RECEIVER_NOT_COLLECTION",
        ),
        (
            DiagnosticCode::StructureMemberNotFound,
            "E_STRUCTURE_MEMBER_NOT_FOUND",
        ),
        (
            DiagnosticCode::ProgressiveInvariantViolated,
            "W_PROGRESSIVE_INVARIANT_VIOLATED",
        ),
        (DiagnosticCode::TypeUndetermined, "E_TYPE_UNDETERMINED"),
        (DiagnosticCode::PrivMemberAccess, "E_PRIV_MEMBER_ACCESS"),
        (DiagnosticCode::PrivRedundant, "E_PRIV_REDUNDANT"),
        (
            DiagnosticCode::SubbodyObjectiveIgnored,
            "W_SUBBODY_OBJECTIVE_IGNORED",
        ),
        (DiagnosticCode::UnknownColorName, "W_UNKNOWN_COLOR_NAME"),
        (
            DiagnosticCode::FdmSlicerUnavailable,
            "W_FDM_SLICER_UNAVAILABLE",
        ),
        (DiagnosticCode::FdmSliceFailed, "W_FDM_SLICE_FAILED"),
        (
            DiagnosticCode::SolverOptimalityUnproven,
            "W_SOLVER_OPTIMALITY_UNPROVEN",
        ),
        (DiagnosticCode::Underdetermined, "W_UNDERDETERMINED"),
        (
            DiagnosticCode::RobustnessFloorInfeasible,
            "E_ROBUSTNESS_FLOOR_INFEASIBLE",
        ),
        (
            DiagnosticCode::CostTradeoffNonMoneyArg,
            "E_COST_TRADEOFF_NON_MONEY",
        ),
        (
            DiagnosticCode::CostTradeoffInvalidLambda,
            "E_COST_TRADEOFF_INVALID_LAMBDA",
        ),
        (
            DiagnosticCode::VariantMissingField,
            "E_VARIANT_MISSING_FIELD",
        ),
        (
            DiagnosticCode::VariantUnknownField,
            "E_VARIANT_UNKNOWN_FIELD",
        ),
        (DiagnosticCode::VariantPayloadType, "E_VARIANT_PAYLOAD_TYPE"),
        (
            DiagnosticCode::VariantDuplicateField,
            "E_VARIANT_DUPLICATE_FIELD",
        ),
        (
            DiagnosticCode::VariantNotInAnnotatedEnum,
            "E_VARIANT_NOT_IN_ANNOTATED_ENUM",
        ),
        (
            DiagnosticCode::PatternUnknownField,
            "E_PATTERN_UNKNOWN_FIELD",
        ),
        (
            DiagnosticCode::PatternMissingField,
            "E_PATTERN_MISSING_FIELD",
        ),
        (
            DiagnosticCode::AnnotationEvalFailed,
            "E_ANNOTATION_EVAL_FAILED",
        ),
        (
            DiagnosticCode::EnumTypeArgConflict,
            "E_ENUM_TYPE_ARG_CONFLICT",
        ),
        (
            DiagnosticCode::ExpressionNestingTooDeep,
            "E_EXPR_NESTING_TOO_DEEP",
        ),
        (
            DiagnosticCode::DimensionedArgRejected,
            "E_DIMENSIONED_ARG_REJECTED",
        ),
        (
            DiagnosticCode::RepresentationBoundUnenforcedOnExport,
            "E_REPR_BOUND_UNENFORCED_ON_EXPORT",
        ),
        (DiagnosticCode::ConstraintInert, "E_CONSTRAINT_INERT"),
        (
            DiagnosticCode::UnknownSubStructure,
            "E_UNKNOWN_SUB_STRUCTURE",
        ),
        (DiagnosticCode::ModulePathMismatch, "E_MODULE_PATH_MISMATCH"),
        (DiagnosticCode::ModuleDeclMissing, "W_MODULE_DECL_MISSING"),
        (
            DiagnosticCode::ForeignModuleUnavailable,
            "E_FOREIGN_MODULE_UNAVAILABLE",
        ),
        (
            DiagnosticCode::ModulePathClaimedTwice,
            "E_MODULE_PATH_CLAIMED_TWICE",
        ),
        (
            DiagnosticCode::DifferentEnumTypesCompared,
            "E_DIFFERENT_ENUM_TYPES_COMPARED",
        ),
        (DiagnosticCode::MeshBudgetExceeded, "E_MESH_BUDGET_EXCEEDED"),
    ];

    /// This code's primary mnemonic (its first [`Self::MNEMONICS`] row), or
    /// `None` when the code has no [`Self::MNEMONICS`] row. Reads the one
    /// bridge table, so it can never disagree with [`Self::from_mnemonic`].
    pub fn mnemonic(self) -> Option<&'static str> {
        Self::MNEMONICS
            .iter()
            .find(|(code, _)| *code == self)
            .map(|(_, m)| *m)
    }

    /// The code a mnemonic names, accepting any row of [`Self::MNEMONICS`]
    /// (primary or severity alias), or `None` for an unknown mnemonic.
    pub fn from_mnemonic(s: &str) -> Option<DiagnosticCode> {
        Self::MNEMONICS
            .iter()
            .find(|(_, m)| *m == s)
            .map(|(code, _)| *code)
    }
}

/// A diagnostic message with location and optional labels.
///
/// # Construction
///
/// Use [`Diagnostic::error`], [`Diagnostic::warning`], or [`Diagnostic::info`] to
/// create a diagnostic, then chain [`Diagnostic::with_code`], [`Diagnostic::with_label`],
/// and/or [`Diagnostic::with_candidates`] as needed.
///
/// Direct struct-literal construction is not supported for external crates:
///
/// ```compile_fail,E0639
/// use reify_core::{Diagnostic, Severity};
/// let _ = Diagnostic {
///     severity: Severity::Error,
///     message: String::new(),
///     labels: vec![],
///     code: None,
///     candidates: vec![],
/// };
/// ```
///
/// **Note on the doctest above:** the `compile_fail,E0639` annotation documents the
/// expected error code but rustdoc does not validate it — the test only asserts that
/// the snippet fails to compile, not *why* it fails. The real enforcement comes from
/// `#[non_exhaustive]` itself: if the attribute is ever removed, this snippet would
/// compile successfully and the test would turn red, reliably signalling the regression.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub labels: Vec<DiagnosticLabel>,
    /// Typed kind of this diagnostic. `None` for legacy emissions that have
    /// not yet been migrated. Producers attach a code via [`Diagnostic::with_code`].
    pub code: Option<DiagnosticCode>,
    /// Machine-readable candidate set for "expected one of …" diagnostics.
    /// Empty for diagnostics that do not enumerate alternatives.
    /// Producers attach via [`Diagnostic::with_candidates`]; consumers
    /// (LSP quick-fixes, IDE error UIs) may read this without parsing the
    /// human-readable message.
    ///
    /// # Invariant: bare FQN entries only
    ///
    /// Each entry is a single bare FQN (e.g. `"foo::ORingSeal"`), NEVER a
    /// composite `name=value,name=value` tuple. Multi-valued or structured
    /// witness summaries (e.g. cross-product witnesses) belong in the
    /// human-readable [`Diagnostic::message`] field; producers that need
    /// to surface a multi-dimensional witness must collapse to the
    /// lex-first leaf's FQNs (or the flat FQN union) before calling
    /// [`Diagnostic::with_candidates`]. Downstream consumers in
    /// `crates/reify-lsp/src/convert.rs` flatten this list verbatim into
    /// the LSP `data` JSON `{"candidates": [...]}` — a quick-fix provider
    /// that splits entries on the FQN convention will silently mis-parse
    /// joined labels. See task 2860 for the contract origin.
    ///
    /// # Single-param vs. multi-param interpretation
    ///
    /// The *shape* of this list differs by emission context:
    ///
    /// - **Single-param "pick one" sites** (e.g. `AutoTypeParamPoolOverflow`,
    ///   `AutoTypeParamNoCandidate`) pack multiple alternative FQNs — a
    ///   consumer should offer each as an independent substitution choice.
    /// - **Multi-param "coherent assignment" sites** (e.g.
    ///   `AutoTypeParamAmbiguous` when ≥2 cross-product assignments exist)
    ///   pack the FQNs of a *single coherent assignment* — one FQN per
    ///   declared parameter in declared order. The entries must be applied
    ///   *together*, not as independent alternatives.
    ///
    /// Consumers that need to distinguish these two shapes must inspect the
    /// [`Diagnostic::code`] field (e.g. `AutoTypeParamAmbiguous` signals the
    /// multi-param case). Treating a multi-param "all-of-these-together" list
    /// as a "pick one" list will produce incoherent quick-fixes. Task 2663
    /// (search-failure diagnostic format) extended this contract to
    /// `AutoTypeParamNoCandidate`'s v0.2 cross-product `0 =>` arm, whose
    /// multi-param prefix-illustration shape is documented at its emitter,
    /// `emit_no_feasible_cross_product_diagnostic` in reify-compiler's
    /// `auto_type_param` module. The
    /// FQN-only invariant above is preserved across both multi-param sites;
    /// any future richer structured representation should layer on rather
    /// than violate it.
    pub candidates: Vec<String>,
}

impl Diagnostic {
    pub fn error(message: impl Into<String>) -> Self {
        Diagnostic {
            severity: Severity::Error,
            message: message.into(),
            labels: Vec::new(),
            code: None,
            candidates: Vec::new(),
        }
    }

    pub fn warning(message: impl Into<String>) -> Self {
        Diagnostic {
            severity: Severity::Warning,
            message: message.into(),
            labels: Vec::new(),
            code: None,
            candidates: Vec::new(),
        }
    }

    pub fn info(message: impl Into<String>) -> Self {
        Diagnostic {
            severity: Severity::Info,
            message: message.into(),
            labels: Vec::new(),
            code: None,
            candidates: Vec::new(),
        }
    }

    pub fn with_label(mut self, label: DiagnosticLabel) -> Self {
        self.labels.push(label);
        self
    }

    /// Attach a typed [`DiagnosticCode`] to this diagnostic.
    ///
    /// Mirrors [`Diagnostic::with_label`]: builder-fluent, takes ownership,
    /// returns `Self`. Callers chain `.with_code(DiagnosticCode::X)` between
    /// `Diagnostic::error(...)` and `.with_label(...)`.
    pub fn with_code(mut self, code: DiagnosticCode) -> Self {
        self.code = Some(code);
        self
    }

    /// Attach a machine-readable candidate list to this diagnostic.
    ///
    /// Mirrors [`Diagnostic::with_code`]: builder-fluent, takes ownership,
    /// returns `Self`. Callers chain `.with_candidates(items)` to expose
    /// the "expected one of …" set as a structured field so downstream
    /// consumers (LSP quick-fixes, IDE error UIs) can read it without
    /// parsing the human-readable message.
    ///
    /// Accepts any `IntoIterator` whose items convert to `String`, so
    /// callers can pass `&[&str]`, an iterator of `&str`, or a
    /// pre-built `Vec<String>` without an intermediate allocation.
    pub fn with_candidates<I, S>(mut self, candidates: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.candidates = candidates.into_iter().map(Into::into).collect();
        self
    }
}

/// A label pointing to a specific location in source code.
#[derive(Debug, Clone)]
pub struct DiagnosticLabel {
    pub span: SourceSpan,
    pub message: String,
}

impl DiagnosticLabel {
    pub fn new(span: SourceSpan, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
        }
    }
}

/// A lightweight reference to a diagnostic (for constraint results etc.)
#[derive(Debug, Clone)]
pub struct DiagnosticRef {
    pub index: usize,
}

// ---------------------------------------------------------------------------
// Hex/wedge swept-mesh diagnostic mapping (task #2992)
// ---------------------------------------------------------------------------

/// Cause of a hex/wedge swept-mesh outcome — success or one of four fall-back
/// reasons — produced by the volume-mesh dispatcher and consumed by
/// [`hex_wedge_mesh_diagnostic`] to build a typed [`Diagnostic`].
///
/// Each variant maps to a distinct [`DiagnosticCode`] (PRD task #11 in
/// `docs/prds/v0_3/hex-wedge-meshing.md`).
///
/// # Dead-code note
///
/// This enum and [`hex_wedge_mesh_diagnostic`] are tested but not yet wired
/// into the dispatcher (`dispatch_volume_mesh` in `reify-eval/src/engine_build.rs`)
/// — that wiring is owned by #4746 (hex/wedge Phase A activation), mirroring
/// the accepted `#[allow(dead_code)]` status of `p2_substitution_diagnostic`
/// (task #2991).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HexWedgeMeshOutcome {
    /// Swept body successfully promoted to hex/wedge elements.
    ///
    /// `hex_count` and `wedge_count` are the element counts in the resulting
    /// mesh; both may be zero for degenerate cases (though this is unusual).
    Promoted {
        /// Number of hexahedral elements in the resulting mesh.
        hex_count: usize,
        /// Number of wedge (prism) elements in the resulting mesh.
        wedge_count: usize,
    },
    /// The swept body has post-sweep finishing operations that Phase A cannot
    /// promote; falls back to tetrahedral meshing.
    ///
    /// Phase B (PRD task #14, axial-finishing operations) will eventually
    /// handle this case.
    PhaseAFinishingOps,
    /// The body geometry is not a valid swept shape (e.g. non-planar profile or
    /// non-translational sweep axis); falls back to tetrahedral meshing.
    InvalidSweepGeometry,
    /// The 2-D profile mesher failed for this body; falls back to tetrahedral
    /// meshing.
    Mesh2dFailure,
    /// The `force_tet` debug flag suppressed hex/wedge promotion; tetrahedral
    /// meshing is used regardless of sweep eligibility.
    ///
    /// `force_tet` and `require_hex_wedge` are mutually exclusive by stdlib
    /// constraint, so this variant is upgrade-exempt under `require_hex_wedge`.
    ForceTet,
}

/// Map a hex/wedge mesh outcome to a typed [`Diagnostic`] with the appropriate
/// [`DiagnosticCode`] and [`Severity`].
///
/// # Severity policy (PRD task #11, `docs/prds/v0_3/hex-wedge-meshing.md`)
///
/// | Outcome               | Default severity | `require_hex_wedge=true` |
/// |-----------------------|-----------------|--------------------------|
/// | `Promoted`            | `Info`          | `Info` (never upgraded)  |
/// | `PhaseAFinishingOps`  | `Info`          | `Error`                  |
/// | `InvalidSweepGeometry`| `Info`          | `Error`                  |
/// | `Mesh2dFailure`       | `Info`          | `Error`                  |
/// | `ForceTet`            | `Info`          | `Info` (upgrade-exempt)  |
///
/// The [`DiagnosticCode`] is **preserved** across the `Info → Error` upgrade so
/// downstream tooling (e.g. the validation task #2993) can match the cause
/// independently of whether `require_hex_wedge` promoted it to an error.
///
/// # Wiring note
///
/// This function is `#[allow(dead_code)]` pending the live wiring of
/// `dispatch_volume_mesh`'s hex/wedge arm (#4746).  That arm will
/// construct a `HexWedgeMeshOutcome` from its internal state and call this fn
/// to obtain the diagnostic to push into `BuildResult.diagnostics`.
///
/// # Placement note
///
/// Unlike the sibling `p2_substitution_diagnostic` (in
/// `reify-eval/src/engine_build.rs` next to its dispatcher), this function and
/// `HexWedgeMeshOutcome` live here in `reify-core` because their inputs are
/// pure primitives (`usize`, `bool`, `&str`) with no `reify-eval`/`reify-solver`
/// dependency.  The future #4746 call site in `dispatch_volume_mesh`
/// should reach into `reify_core::diagnostics::{HexWedgeMeshOutcome,
/// hex_wedge_mesh_diagnostic}` rather than duplicating the mapping there.
#[allow(dead_code)]
pub fn hex_wedge_mesh_diagnostic(
    outcome: &HexWedgeMeshOutcome,
    require_hex_wedge: bool,
    body_label: &str,
) -> Diagnostic {
    // Invariant guard: force_tet=true and require_hex_wedge=true are mutually
    // exclusive by stdlib constraint.  A ForceTet outcome therefore must never
    // arrive with require_hex_wedge=true.  The guard fires only in debug builds,
    // so the production code path remains unchanged; it surfaces the violation
    // at the call site (#4746) rather than relying solely on the upstream
    // stdlib enforcement that is not yet wired.
    debug_assert!(
        !(require_hex_wedge && matches!(outcome, HexWedgeMeshOutcome::ForceTet)),
        "invariant violated: force_tet and require_hex_wedge are mutually exclusive; \
         a ForceTet outcome must never be paired with require_hex_wedge=true"
    );

    // Helper shared by the three genuine fall-back causes (PhaseAFinishingOps,
    // InvalidSweepGeometry, Mesh2dFailure).  Centralises the severity-upgrade
    // rule so that changing it in one place automatically applies to all three.
    // Promoted and ForceTet are upgrade-exempt and do NOT use this helper.
    fn fallback(msg: String, require: bool) -> Diagnostic {
        if require { Diagnostic::error(msg) } else { Diagnostic::info(msg) }
    }

    match outcome {
        HexWedgeMeshOutcome::Promoted { hex_count, wedge_count } => {
            // Success path — always Info regardless of require_hex_wedge.
            Diagnostic::info(format!(
                "Body {body_label} meshed as {hex_count} hex / {wedge_count} wedge"
            ))
            .with_code(DiagnosticCode::HexWedgePromoted)
        }
        HexWedgeMeshOutcome::PhaseAFinishingOps => {
            let msg = format!(
                "Body {body_label} has post-sweep finishing operations that Phase A \
                 cannot promote to hex/wedge; falling back to tetrahedral meshing. \
                 Phase B (PRD task #14, axial-finishing operations) will eventually \
                 handle this case."
            );
            fallback(msg, require_hex_wedge)
                .with_code(DiagnosticCode::HexWedgePhaseAFinishingOps)
        }
        HexWedgeMeshOutcome::InvalidSweepGeometry => {
            let msg = format!(
                "Body {body_label} is not a valid swept shape (invalid sweep geometry); \
                 falling back to tetrahedral meshing."
            );
            fallback(msg, require_hex_wedge)
                .with_code(DiagnosticCode::HexWedgeInvalidSweepGeometry)
        }
        HexWedgeMeshOutcome::Mesh2dFailure => {
            let msg = format!(
                "Body {body_label}: 2-D profile meshing failed; \
                 falling back to tetrahedral meshing."
            );
            fallback(msg, require_hex_wedge)
                .with_code(DiagnosticCode::HexWedge2dMeshFailure)
        }
        HexWedgeMeshOutcome::ForceTet => {
            // force_tet is upgrade-exempt; always Info regardless of require_hex_wedge.
            Diagnostic::info(format!(
                "Body {body_label}: hex/wedge promotion suppressed by force_tet debug flag; \
                 using tetrahedral meshing."
            ))
            .with_code(DiagnosticCode::HexWedgeForceTet)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Diagnostic, DiagnosticCode, SourceSpan};

    #[test]
    fn prelude_sentinel_is_prelude() {
        assert!(
            SourceSpan::prelude().is_prelude(),
            "SourceSpan::prelude() must satisfy is_prelude()"
        );
    }

    #[test]
    fn empty_zero_is_not_prelude() {
        assert!(
            !SourceSpan::empty(0).is_prelude(),
            "SourceSpan::empty(0) must NOT satisfy is_prelude()"
        );
    }

    #[test]
    fn regular_span_is_not_prelude() {
        assert!(
            !SourceSpan::new(0, 5).is_prelude(),
            "SourceSpan::new(0, 5) must NOT satisfy is_prelude()"
        );
    }

    #[test]
    fn prelude_distinct_from_empty_zero() {
        assert_ne!(
            SourceSpan::prelude(),
            SourceSpan::empty(0),
            "SourceSpan::prelude() must be distinct from SourceSpan::empty(0)"
        );
    }

    /// `Diagnostic::error` defaults `code` to `None` — opt-in via `with_code` only.
    #[test]
    fn diagnostic_default_code_is_none() {
        let d = Diagnostic::error("x");
        assert_eq!(d.code, None);
    }

    /// `with_code` attaches the supplied `DiagnosticCode` and is fluent (returns `Self`).
    #[test]
    fn diagnostic_with_code_attaches_code() {
        let d = Diagnostic::error("x").with_code(DiagnosticCode::TraitNotImplemented);
        assert_eq!(d.code, Some(DiagnosticCode::TraitNotImplemented));
    }

    /// `Diagnostic::error` defaults `candidates` to empty — opt-in via `with_candidates` only.
    #[test]
    fn diagnostic_default_candidates_is_empty() {
        let d = Diagnostic::error("x");
        assert_eq!(d.candidates, Vec::<String>::new());
    }

    /// `with_candidates` attaches the supplied candidate list and is fluent (returns `Self`).
    /// Verify that it chains with other builder methods.
    #[test]
    fn diagnostic_with_candidates_attaches_candidates() {
        let d = Diagnostic::error("x").with_candidates(vec!["A".to_string(), "B".to_string()]);
        assert_eq!(d.candidates, vec!["A".to_string(), "B".to_string()]);
        // Fluency check: with_candidates composes with with_code and with_label
        use super::DiagnosticLabel;
        use super::SourceSpan;
        let d2 = Diagnostic::error("y")
            .with_code(DiagnosticCode::TraitNotImplemented)
            .with_candidates(vec!["X".to_string()])
            .with_label(DiagnosticLabel::new(SourceSpan::prelude(), "lbl"));
        assert_eq!(d2.candidates, vec!["X".to_string()]);
        assert_eq!(d2.code, Some(DiagnosticCode::TraitNotImplemented));
        assert_eq!(d2.labels.len(), 1);
    }

    /// Every code keeps each constructor's severity, and its serde wire name is its own identifier.
    #[test]
    fn every_code_has_one_wire_name_and_attaches_at_every_severity() {
        #[cfg(feature = "serde")]
        use std::collections::HashSet;
        use strum::VariantArray;

        assert!(!DiagnosticCode::VARIANTS.is_empty());
        #[cfg(feature = "serde")]
        let mut wire_names = HashSet::new();
        for &code in DiagnosticCode::VARIANTS {
            for d in [
                Diagnostic::error("m"),
                Diagnostic::warning("m"),
                Diagnostic::info("m"),
            ] {
                let severity = d.severity;
                let d = d.with_code(code);
                assert_eq!(
                    (d.severity, d.code),
                    (severity, Some(code)),
                    "{code:?}: with_code must attach the code and keep the {severity:?} severity"
                );
            }
            #[cfg(feature = "serde")]
            {
                let ident = format!("{code:?}");
                let wire = serde_json::to_value(code)
                    .unwrap_or_else(|e| panic!("{code:?}: serialize failed: {e}"));
                assert_eq!(
                    wire,
                    serde_json::Value::String(ident.clone()),
                    "{code:?}: the wire form must be the variant identifier"
                );
                let back = serde_json::from_value::<DiagnosticCode>(wire)
                    .unwrap_or_else(|e| panic!("{code:?}: deserialize failed: {e}"));
                assert_eq!(
                    back, code,
                    "{code:?}: the wire form must deserialize to the same code"
                );
                assert!(
                    wire_names.insert(ident),
                    "{code:?}: its wire name is shared with another code"
                );
            }
        }
    }

    /// `DiagnosticInfo.has_location` round-trips through serde:
    /// (a) `has_location: false` serializes to JSON key `"has_location"` with value `false`
    /// — the field is never skipped, always present on the wire; (b) deserializing a JSON
    /// object that omits `has_location` yields `has_location == true` — pinning the
    /// backward-compat `#[serde(default = "default_has_location")]` contract so older
    /// payloads and un-updated consumers are treated as line-tied.
    ///
    /// RED until step-5 adds the field and `default_has_location` helper to `DiagnosticInfo`.
    #[cfg(feature = "serde")]
    #[test]
    fn diagnostic_info_has_location_serde_wire_and_default() {
        use super::DiagnosticInfo;

        // (a) Serialize: has_location: false must produce JSON key "has_location" = false.
        let info = DiagnosticInfo {
            file_path: "test.ri".to_owned(),
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            severity: "Error".to_owned(),
            message: "test".to_owned(),
            code: None,
            has_location: false,
        };
        let v = serde_json::to_value(&info).unwrap();
        assert_eq!(
            v["has_location"],
            serde_json::Value::Bool(false),
            "has_location: false must serialize to JSON false under key 'has_location'"
        );

        // (b) Deserialize: omitting has_location from JSON must yield has_location == true
        //     (backward-compat: older payloads without the field are treated as line-tied).
        let json = serde_json::json!({
            "file_path": "test.ri",
            "line": 1,
            "column": 1,
            "end_line": 1,
            "end_column": 1,
            "severity": "Error",
            "message": "test",
            "code": null
        });
        let deserialized: DiagnosticInfo = serde_json::from_value(json).unwrap();
        assert!(
            deserialized.has_location,
            "missing `has_location` in JSON must deserialize as true (backward-compat default)"
        );
    }

    /// Task 2992 step-1 (RED): `hex_wedge_mesh_diagnostic` with `Promoted{hex_count:4,
    /// wedge_count:2}` and `require_hex_wedge=false` must emit `Severity::Info`,
    /// `code==Some(DiagnosticCode::HexWedgePromoted)`, and
    /// `message=="Body B1 meshed as 4 hex / 2 wedge"`.
    ///
    /// Additionally, the same outcome with `require_hex_wedge=true` must STILL be
    /// `Severity::Info` (success is never upgraded regardless of the require flag).
    ///
    /// RED until step-2 adds `DiagnosticCode::HexWedgePromoted`, `HexWedgeMeshOutcome`,
    /// and `hex_wedge_mesh_diagnostic`.
    #[test]
    fn hex_wedge_promoted_emits_info_with_code_and_count_message() {
        use super::{HexWedgeMeshOutcome, Severity, hex_wedge_mesh_diagnostic};

        let outcome = HexWedgeMeshOutcome::Promoted { hex_count: 4, wedge_count: 2 };

        // require_hex_wedge=false: Info + correct code + exact message
        let d = hex_wedge_mesh_diagnostic(&outcome, false, "B1");
        assert_eq!(d.severity, Severity::Info);
        assert_eq!(d.code, Some(DiagnosticCode::HexWedgePromoted));
        assert_eq!(d.message, "Body B1 meshed as 4 hex / 2 wedge");

        // require_hex_wedge=true: success is NEVER upgraded — still Info
        let d2 = hex_wedge_mesh_diagnostic(&outcome, true, "B1");
        assert_eq!(d2.severity, Severity::Info);
        assert_eq!(d2.code, Some(DiagnosticCode::HexWedgePromoted));

        // Degenerate case: zero hex and zero wedge counts — doc explicitly
        // allows this; confirm message formats sensibly and severity stays Info.
        let zero_outcome = HexWedgeMeshOutcome::Promoted { hex_count: 0, wedge_count: 0 };
        let d3 = hex_wedge_mesh_diagnostic(&zero_outcome, false, "B2");
        assert_eq!(d3.severity, Severity::Info);
        assert_eq!(d3.code, Some(DiagnosticCode::HexWedgePromoted));
        assert_eq!(d3.message, "Body B2 meshed as 0 hex / 0 wedge");
    }

    /// Task 2992 step-3 (RED→GREEN): the three genuine fall-back causes default
    /// to `Severity::Info` with distinct diagnostic codes, and each message
    /// contains the body label.
    ///
    /// Verifies that with `require_hex_wedge=false`:
    /// - `PhaseAFinishingOps` → `Info` + `HexWedgePhaseAFinishingOps` + message ∋ "B1"
    /// - `InvalidSweepGeometry` → `Info` + `HexWedgeInvalidSweepGeometry` + message ∋ "B1"
    /// - `Mesh2dFailure` → `Info` + `HexWedge2dMeshFailure` + message ∋ "B1"
    ///
    /// RED until step-4 adds these three variants to `HexWedgeMeshOutcome` and their
    /// arms to `hex_wedge_mesh_diagnostic`.
    #[test]
    fn hex_wedge_fallback_causes_default_to_info_with_distinct_codes() {
        use super::{HexWedgeMeshOutcome, Severity, hex_wedge_mesh_diagnostic};

        // The durable contract is the distinct DiagnosticCode per arm; the
        // body-label check ensures the message references the body being meshed.
        // Prose-substring pinning is intentionally omitted — the code assertions
        // already distinguish the arms, and wording changes should not break tests.
        let cases = [
            (HexWedgeMeshOutcome::PhaseAFinishingOps, DiagnosticCode::HexWedgePhaseAFinishingOps),
            (
                HexWedgeMeshOutcome::InvalidSweepGeometry,
                DiagnosticCode::HexWedgeInvalidSweepGeometry,
            ),
            (HexWedgeMeshOutcome::Mesh2dFailure, DiagnosticCode::HexWedge2dMeshFailure),
        ];

        for (outcome, expected_code) in &cases {
            let d = hex_wedge_mesh_diagnostic(outcome, false, "B1");
            assert_eq!(d.severity, Severity::Info, "expected Info for {expected_code:?}");
            assert_eq!(d.code, Some(*expected_code), "wrong code for {expected_code:?}");
            assert!(
                d.message.contains("B1"),
                "message should mention body label 'B1', got: {:?}",
                d.message
            );
        }

        // All three codes must be distinct.
        assert_ne!(
            DiagnosticCode::HexWedgePhaseAFinishingOps,
            DiagnosticCode::HexWedgeInvalidSweepGeometry
        );
        assert_ne!(
            DiagnosticCode::HexWedgeInvalidSweepGeometry,
            DiagnosticCode::HexWedge2dMeshFailure
        );
        assert_ne!(
            DiagnosticCode::HexWedgePhaseAFinishingOps,
            DiagnosticCode::HexWedge2dMeshFailure
        );
    }

    /// Task 2992 step-5 (RED→GREEN): `require_hex_wedge=true` upgrades all three
    /// genuine fall-back causes from `Info` to `Error`.
    ///
    /// Verifies that the `DiagnosticCode` is **unchanged** (same variant as the
    /// Info path) and that the message is also unchanged, so downstream tooling
    /// can match the cause independent of severity.
    ///
    /// RED until step-6 implements the severity-selection rule in
    /// `hex_wedge_mesh_diagnostic`.
    #[test]
    fn hex_wedge_require_hex_wedge_upgrades_fallbacks_to_error() {
        use super::{HexWedgeMeshOutcome, Severity, hex_wedge_mesh_diagnostic};

        let cases = [
            (
                HexWedgeMeshOutcome::PhaseAFinishingOps,
                DiagnosticCode::HexWedgePhaseAFinishingOps,
            ),
            (
                HexWedgeMeshOutcome::InvalidSweepGeometry,
                DiagnosticCode::HexWedgeInvalidSweepGeometry,
            ),
            (
                HexWedgeMeshOutcome::Mesh2dFailure,
                DiagnosticCode::HexWedge2dMeshFailure,
            ),
        ];

        for (outcome, expected_code) in &cases {
            // require_hex_wedge=false baseline
            let info_d = hex_wedge_mesh_diagnostic(outcome, false, "B1");
            // require_hex_wedge=true must upgrade to Error
            let err_d = hex_wedge_mesh_diagnostic(outcome, true, "B1");

            assert_eq!(
                err_d.severity,
                Severity::Error,
                "expected Error with require_hex_wedge=true for {expected_code:?}"
            );
            // Code is preserved across the severity upgrade.
            assert_eq!(
                err_d.code,
                Some(*expected_code),
                "code must be unchanged for {expected_code:?}"
            );
            // Message is unchanged.
            assert_eq!(
                err_d.message, info_d.message,
                "message must be unchanged across severity upgrade for {expected_code:?}"
            );
        }
    }

    /// Task 2992 step-7 (RED→GREEN): `ForceTet` emits `Severity::Info` with the
    /// `HexWedgeForceTet` code.
    ///
    /// The PRD "debug / debug (no upgrade)" rule means `ForceTet` is
    /// upgrade-exempt: `require_hex_wedge=true` may not legally co-occur with a
    /// `ForceTet` outcome (the stdlib enforces `!(force_tet && require_hex_wedge)`
    /// and `hex_wedge_mesh_diagnostic` has a `debug_assert!` to catch violations
    /// at the call boundary), so the upgrade path is guarded rather than tested.
    ///
    /// Also verifies the `HexWedgeForceTet` code is distinct from the
    /// fall-back codes and from `HexWedgePromoted`.
    ///
    /// RED until step-8 adds `HexWedgeForceTet`, the `ForceTet` variant, and
    /// its arm in `hex_wedge_mesh_diagnostic`.
    #[test]
    fn hex_wedge_force_tet_is_info_and_upgrade_exempt() {
        use super::{HexWedgeMeshOutcome, Severity, hex_wedge_mesh_diagnostic};

        let outcome = HexWedgeMeshOutcome::ForceTet;

        // The only valid call: force_tet and require_hex_wedge are mutually exclusive
        // by stdlib constraint, so require_hex_wedge must always be false here.
        // hex_wedge_mesh_diagnostic has a debug_assert! that catches violations.
        let d = hex_wedge_mesh_diagnostic(&outcome, false, "B1");
        assert_eq!(d.severity, Severity::Info);
        assert_eq!(d.code, Some(DiagnosticCode::HexWedgeForceTet));

        // Distinct from other HexWedge* codes.
        assert_ne!(DiagnosticCode::HexWedgeForceTet, DiagnosticCode::HexWedgePromoted);
        assert_ne!(
            DiagnosticCode::HexWedgeForceTet,
            DiagnosticCode::HexWedgePhaseAFinishingOps
        );
        assert_ne!(
            DiagnosticCode::HexWedgeForceTet,
            DiagnosticCode::HexWedgeInvalidSweepGeometry
        );
        assert_ne!(DiagnosticCode::HexWedgeForceTet, DiagnosticCode::HexWedge2dMeshFailure);
    }

    /// Task 2992 amendment: pin the `debug_assert!` invariant guard in
    /// `hex_wedge_mesh_diagnostic` that prevents a `ForceTet` outcome from being
    /// paired with `require_hex_wedge=true`.
    ///
    /// Runs only in debug builds (`cfg(debug_assertions)`), where `debug_assert!`
    /// fires.  This ensures a future refactor that weakens or removes the guard is
    /// caught by the test suite rather than silently regressing.
    ///
    /// The valid `require_hex_wedge=false` path (the only legal call when
    /// `force_tet=true`) is covered by `hex_wedge_force_tet_is_info_and_upgrade_exempt`.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "force_tet and require_hex_wedge are mutually exclusive")]
    fn hex_wedge_force_tet_with_require_hex_wedge_panics_in_debug() {
        use super::{HexWedgeMeshOutcome, hex_wedge_mesh_diagnostic};
        // ForceTet + require_hex_wedge=true violates the stdlib constraint
        // !(force_tet && require_hex_wedge); the debug_assert! must catch this.
        hex_wedge_mesh_diagnostic(&HexWedgeMeshOutcome::ForceTet, true, "B1");
    }

    /// Task 2992 step-9 (RED→GREEN): the `PhaseAFinishingOps` diagnostic message
    /// must contain the substring `"Phase B"`, pinning the PRD's requirement that
    /// the post-sweep-modifications fall-back notes that Phase B (PRD task #14,
    /// axial-finishing operations) will eventually handle this case.
    ///
    /// Only the `Info` path (`require_hex_wedge=false`) is asserted here, because
    /// `hex_wedge_require_hex_wedge_upgrades_fallbacks_to_error` already verifies
    /// that the `Error` path uses an identical message string.  Checking both paths
    /// against `"Phase B"` would pin the same prose twice, making innocuous wording
    /// changes break two tests instead of one without adding coverage.
    ///
    /// RED until step-10 finalizes the `PhaseAFinishingOps` message wording.
    #[test]
    fn hex_wedge_phase_a_message_mentions_phase_b() {
        use super::{HexWedgeMeshOutcome, hex_wedge_mesh_diagnostic};

        let outcome = HexWedgeMeshOutcome::PhaseAFinishingOps;

        // Verify on the Info path only — message equality across severity levels is
        // already covered by hex_wedge_require_hex_wedge_upgrades_fallbacks_to_error.
        let info_d = hex_wedge_mesh_diagnostic(&outcome, false, "B1");
        assert!(
            info_d.message.contains("Phase B"),
            "PhaseAFinishingOps message must mention 'Phase B', got: {:?}",
            info_d.message
        );
    }
}

/// A diagnostic (error/warning) projected to human-readable line/column positions.
///
/// This is a presentation type — it holds 1-based `line`/`column` positions
/// derived from `SourceSpan` byte-offsets via `byte_offset_to_line_col`.
/// It lives in reify-core (not reify-mcp) so that the engine layer can produce
/// it without importing from the MCP adapter layer.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DiagnosticInfo {
    pub file_path: String,
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub severity: String,
    pub message: String,
    pub code: Option<String>,
    /// Whether this diagnostic carries a real, line-tied source span.
    ///
    /// `true` means the `line`/`column`/`end_line`/`end_column` fields reflect an
    /// actual span from the compiled source (a first `Diagnostic::labels` entry
    /// whose span is not [`SourceSpan::prelude`]).
    /// `false` means the positions are synthetic (hardcoded 1/1/1/1) and do NOT
    /// point at a meaningful source location — e.g. module-level hot-reload staleness
    /// errors where no span is available, or a diagnostic re-homed from an
    /// imported module, whose spans index that module, not this source.
    ///
    /// Consumers (β span-less render, γ span-less refusal) use this flag to avoid
    /// navigating the editor to a fake line 1 for span-less diagnostics.
    ///
    /// **Wire default:** a JSON payload that omits `has_location` deserializes as
    /// `true` (line-tied) to preserve backward compatibility with older serializers
    /// and un-updated consumers.
    #[cfg_attr(feature = "serde", serde(default = "default_has_location"))]
    pub has_location: bool,
}

/// Serde default for [`DiagnosticInfo::has_location`]: `true` (line-tied).
///
/// Returning `true` makes a JSON payload that omits `has_location` deserialize as
/// line-tied, preserving backward-compat for older serializers and un-updated consumers.
#[cfg(feature = "serde")]
fn default_has_location() -> bool {
    true
}
