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
    /// - Both `reify_types::byte_offset_to_line_col` and the GUI/LSP fast path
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
/// Test assertions and downstream tooling (e.g. the MCP wire layer) match on
/// `DiagnosticCode` rather than on substrings of `Diagnostic.message`, so
/// reword-the-message changes do not break tests or downstream consumers.
///
/// `#[non_exhaustive]` lets future variants be added without breaking external
/// match exhaustiveness. The serde derives are feature-gated to mirror the
/// `Severity` enum, and `rename_all = "PascalCase"` keeps the wire identifier
/// stable (e.g. `"TraitNotImplemented"`).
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
    /// Error: an assignment in a sub's braces names a path of two or more names.
    AssignmentPathNotSupported,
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
    /// Warning: a declared modal option is not honored by the lumped modal analysis.
    ModalOptionUnsupported,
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
    /// Origin: `crates/reify-eval/src/engine_eval.rs` —
    ///          `detect_robustness_floor_applied` post-pass in `pub fn eval`, wired
    ///          immediately after `detect_underdetermined`.
    /// Severity: `Info` (set at the construction site in the post-pass).
    ///
    /// Emitted once per qualifying template when the DimensionalSolver synthesises
    /// a robustness floor for a Money-dimensioned cost-minimisation objective
    /// (`RobustnessFloorApplied` ← scope_qualifies_for_robustness_floor: objective
    /// is Money + ≥1 inequality constraint).  The floor parks each resolved auto
    /// value OFF the constraint boundary by a default margin
    /// (max(REL_MARGIN × |bound|, ABS_FLOOR_SI)).
    ///
    /// See also: `RobustnessFloorInfeasible` (the Error counterpart emitted by the
    /// solver when the floor makes the problem infeasible).
    ///
    /// The PRD-prose mnemonic for this code is `I_ROBUSTNESS_FLOOR_APPLIED`
    /// (see `docs/prds/v0_6/continuous-cost-minimisation.md` §2.2 / §8.1).
    RobustnessFloorApplied,
    /// Origin: `crates/reify-constraints/src/solver.rs` — `DimensionalSolver`
    ///          `solve_core_with_sd_tolerance` Infeasible path.
    /// Severity: `Error` (set at the construction site in the solver).
    ///
    /// Emitted when the robustness floor added for a Money-dimensioned
    /// cost-minimisation objective makes the constraint system infeasible, while
    /// the un-floored constraint box is itself feasible.  The distinct code lets
    /// downstream tooling distinguish "inherently infeasible constraints" (which
    /// carry `ConstraintUnsatisfiable`) from "infeasible only because of the
    /// robustness margin" (this code), so the user can either relax the design
    /// or reduce the margin.
    ///
    /// See also: `RobustnessFloorApplied` (the Info counterpart emitted by eval
    /// when the floor is applied but the problem remains feasible).
    ///
    /// The PRD-prose mnemonic for this code is `E_ROBUSTNESS_FLOOR_INFEASIBLE`
    /// (see `docs/prds/v0_6/continuous-cost-minimisation.md` §2.2 / §8.1).
    RobustnessFloorInfeasible,
    /// Origin: `crates/reify-compiler/src/entity.rs` — special-form typing for
    ///          `minimize cost_robustness_tradeoff(cost_expr, λ)` (task γ #4791).
    /// Severity: `Error` (set at the construction site in the compiler).
    ///
    /// Emitted when the first argument of a `cost_robustness_tradeoff(cost_expr, λ)`
    /// call does not type as `Type::Scalar { dimension: MONEY }`. Independent of
    /// (co-emittable with) `CostTradeoffInvalidLambda` — a call can fail both checks
    /// at once (e.g. `cost_robustness_tradeoff(<length-expr>, 2.0)`).
    ///
    /// The PRD-prose mnemonic for this code is `E_COST_TRADEOFF_NON_MONEY`
    /// (see `docs/prds/v0_6/continuous-cost-minimisation.md` §2.4 / §8.1).
    CostTradeoffNonMoneyArg,
    /// Origin: `crates/reify-compiler/src/entity.rs` — special-form typing for
    ///          `minimize cost_robustness_tradeoff(cost_expr, λ)` (task γ #4791).
    /// Severity: `Error` (set at the construction site in the compiler).
    ///
    /// Emitted when the second argument (`λ`) of a `cost_robustness_tradeoff(cost_expr, λ)`
    /// call is not a compile-time numeric literal in `[0, 1]` — v1 requires λ to be
    /// compile-time-known for the two-anchor solve (PRD §9 Q4; runtime/auto λ is future
    /// work). Independent of (co-emittable with) `CostTradeoffNonMoneyArg`.
    ///
    /// The PRD-prose mnemonic for this code is `E_COST_TRADEOFF_INVALID_LAMBDA`
    /// (see `docs/prds/v0_6/continuous-cost-minimisation.md` §2.4 / §8.1).
    CostTradeoffInvalidLambda,
    /// Origin: `crates/reify-compiler/src/variant_construct.rs` — named-field
    ///          enum-variant construction field-set check (task δ #3942).
    /// Severity: `Error` (set at the construction site in the variant checker).
    ///
    /// Emitted when a brace-form variant construction `Variant { ... }`
    /// (e.g. `Rect { width: 20mm }`) omits a field that the variant declares
    /// in its named-field payload (`Rect` declares both `width` and `height`).
    /// Canonical message form:
    /// `"variant '<variant>' is missing field '<field>'"`.
    ///
    /// See also: `VariantUnknownField` (a supplied field not declared by the
    /// variant) and `VariantPayloadType` (a supplied field whose value type
    /// mismatches the declared field type).
    ///
    /// The PRD-prose mnemonic for this code is `E_VARIANT_MISSING_FIELD`
    /// (see `docs/prds/v0_6/data-carrying-enums.md` §7.3 / §11 Q1).
    VariantMissingField,
    /// Origin: `crates/reify-compiler/src/variant_construct.rs` — named-field
    ///          enum-variant construction field-set check (task δ #3942).
    /// Severity: `Error` (set at the construction site in the variant checker).
    ///
    /// Emitted when a brace-form variant construction `Variant { ... }` supplies
    /// a field name that the variant does not declare. This includes supplying
    /// any field to a bare/`Unit` variant (whose declared field set is empty),
    /// e.g. `Point { x: 1mm }` where `Point` carries no payload, as well as a
    /// misspelled or extraneous field on a named-field variant, e.g.
    /// `Circle { diameter: 5mm }` where `Circle` declares `radius`.
    /// Canonical message form:
    /// `"variant '<variant>' has no field '<field>'"`.
    ///
    /// See also: `VariantMissingField` (a declared field that was not supplied)
    /// and `VariantPayloadType` (a supplied field whose value type mismatches
    /// the declared field type).
    ///
    /// The PRD-prose mnemonic for this code is `E_VARIANT_UNKNOWN_FIELD`
    /// (see `docs/prds/v0_6/data-carrying-enums.md` §7.3 / §11 Q1).
    VariantUnknownField,
    /// Origin: `crates/reify-compiler/src/variant_construct.rs` — named-field
    ///          enum-variant construction payload type check (task δ #3942).
    /// Severity: `Error` (set at the construction site in the variant checker).
    ///
    /// Emitted when a brace-form variant construction supplies a declared field
    /// whose value expression has a type incompatible with the field's declared
    /// type, e.g. `Circle { radius: "x" }` where `radius` is declared `Length`
    /// but the supplied value is a `String`. The field-set is correct (the
    /// field is declared and supplied); only the value type mismatches. The
    /// check uses `type_compat::type_compatible(declared, actual)`.
    /// Canonical message form:
    /// `"field '<field>' of variant '<variant>' expects type <declared>, got <actual>"`.
    ///
    /// See also: `VariantMissingField` and `VariantUnknownField` (the field-set
    /// checks, which run before this type check).
    ///
    /// The PRD-prose mnemonic for this code is `E_VARIANT_PAYLOAD_TYPE`
    /// (see `docs/prds/v0_6/data-carrying-enums.md` §7.3 / §11 Q1).
    VariantPayloadType,
    /// Origin: `crates/reify-compiler/src/variant_construct.rs` — named-field
    ///          enum-variant construction field-set check (task δ #3942).
    /// Severity: `Error` (set at the construction site in the variant checker).
    ///
    /// Emitted when a brace-form variant construction `Variant { ... }` supplies
    /// the SAME field name more than once, e.g.
    /// `Rect { width: 20mm, width: 10mm, height: 5mm }`. The grammar permits the
    /// repeated key syntactically, but value assembly takes the FIRST occurrence
    /// in declaration order and would otherwise silently drop the rest — a quiet
    /// correctness footgun for a typo'd repeated field. One diagnostic is emitted
    /// per extra (2nd, 3rd, …) occurrence.
    /// Canonical message form:
    /// `"variant '<variant>' has duplicate field '<field>'"`.
    ///
    /// See also: `VariantMissingField`, `VariantUnknownField`, and
    /// `VariantPayloadType` (the other construction field-set / type checks).
    ///
    /// The PRD-prose mnemonic for this code is `E_VARIANT_DUPLICATE_FIELD`
    /// (illustrative, per `docs/prds/v0_6/data-carrying-enums.md` §11 Q1 —
    /// codes are tactical; this one is additive to the three illustrative codes).
    VariantDuplicateField,
    /// Origin: `crates/reify-compiler/src/variant_construct.rs` — brace-form
    ///          variant-head resolution under a binding annotation (task #8879).
    /// Severity: `Error` (set at the construction site in the variant checker).
    ///
    /// Emitted when a brace-form variant construction `Variant { ... }` is the
    /// value of a binding whose annotation names an enum that does not declare
    /// the variant, e.g. `let p : A = W { x: 1mm }` where only `B` declares
    /// `W`. The annotation decides the enum, so the construction is rejected
    /// rather than silently building a different enum that happens to declare
    /// the variant. The construction is poisoned, so the binding site reports
    /// no second type mismatch.
    /// Canonical message form:
    /// `"variant '<variant>' is not declared by enum '<enum>', the binding's annotated type"`.
    ///
    /// See also: `VariantMissingField`, `VariantUnknownField`,
    /// `VariantPayloadType`, and `VariantDuplicateField` (the construction
    /// field-set / type checks, which run once the head has resolved).
    ///
    /// The PRD-prose mnemonic for this code is `E_VARIANT_NOT_IN_ANNOTATED_ENUM`.
    VariantNotInAnnotatedEnum,
    /// Origin: `crates/reify-compiler/src/expr.rs` — named-field enum-variant
    ///          match pattern field-set check (task ε #3944).
    /// Severity: `Error` (set at the match-arm site in the pattern compiler).
    ///
    /// Emitted when a brace-form variant match pattern `Variant { field: binder,
    /// ... }` binds a field name that the variant does not declare. This includes
    /// any field bound against a bare/`Unit` variant (whose declared set is empty),
    /// as well as a misspelled or extraneous field on a named-field variant, e.g.
    /// `Circle { diameter: d } => ...` where `Circle` declares `radius`.
    /// Canonical message form:
    /// `"pattern for variant '<variant>' binds unknown field '<field>'"`.
    ///
    /// See also: `PatternMissingField` (a declared field not bound by the pattern)
    /// and `VariantUnknownField` (the analogous construction-side check).
    ///
    /// The PRD-prose mnemonic for this code is `E_PATTERN_UNKNOWN_FIELD`
    /// (see `docs/prds/v0_6/data-carrying-enums.md` §7.3 / §11 Q1).
    PatternUnknownField,
    /// Origin: `crates/reify-compiler/src/expr.rs` — named-field enum-variant
    ///          match pattern field-set check (task ε #3944).
    /// Severity: `Error` (set at the match-arm site in the pattern compiler).
    ///
    /// Emitted when a brace-form variant match pattern `Variant { field: binder,
    /// ... }` omits a field that the variant declares in its named-field payload.
    /// For example `Rect { width: w } => ...` where `Rect` declares both `width`
    /// and `height` — the pattern must bind every declared field (PRD §4.3 / INV-1).
    /// Canonical message form:
    /// `"pattern for variant '<variant>' is missing field '<field>'"`.
    ///
    /// See also: `PatternUnknownField` (a bound field not declared by the variant)
    /// and `VariantMissingField` (the analogous construction-side check).
    ///
    /// The PRD-prose mnemonic for this code is `E_PATTERN_MISSING_FIELD`
    /// (see `docs/prds/v0_6/data-carrying-enums.md` §7.3 / §11 Q1).
    PatternMissingField,

    /// Origin: `crates/reify-eval/src/engine_eval.rs` (post-eval annotation-eval
    /// driver pass, annotation-args ε task #3556).
    ///
    /// Emitted as a `Severity::Error` when a `AtMaterialization` annotation arg
    /// expression evaluation fails at structure-instance materialization time.
    /// There are two failure modes, both replacing the instance cell with
    /// `Value::Undef` (Determined) so downstream consumers never observe a
    /// partially-materialized instance:
    ///
    /// 1. The compiled expression evaluates to `Value::Undef` — the expression
    ///    contained an unresolved identifier or other eval-time failure.
    ///    Canonical message form:
    ///    `"annotation @<name> arg '<arg>' on '<cell>': materialization-time evaluation failed (eval returned Undef)"`.
    ///
    /// 2. The evaluated value's kind does not match the schema `ArgType` (e.g.
    ///    the expression evaluated to `Value::Bool` but the arg expects `Real`).
    ///    Canonical message form:
    ///    `"annotation @<name> arg '<arg>' on '<cell>': materialization-time evaluation failed (type mismatch)"`.
    ///
    /// The PRD-prose mnemonic for this code is `E_ANNOTATION_EVAL_FAILED`
    /// (severity convention: `E_*` → Error). Registered in task #3556
    /// (annotation-args ε, PRD §4 Phase 2 LEAF).
    AnnotationEvalFailed,
    /// Origin: `crates/reify-compiler/src/annotations/schema.rs::check_allow_indeterminate_args`
    /// (task #6793, driver-contract λ).
    ///
    /// Emitted when `@allow_indeterminate`, a bare marker, is written with
    /// arguments. The arguments are ignored and the marker still applies, so
    /// an argument such as `(false)` cannot opt out silently.
    ///
    /// Not yet uniform: `@solid`'s equivalent "takes no arguments" warning
    /// (`check_solid_args`) and the `@shell` / `@display` "extra arguments will
    /// be ignored" warnings are still uncoded, so a filter on this code misses
    /// them.
    ///
    /// Canonical message: `"@allow_indeterminate takes no arguments; the
    /// arguments are ignored and the Indeterminate tolerance applies"`.
    ///
    /// Severity: Warning.
    AnnotationArgsIgnored,
    /// Origin: `crates/reify-compiler/src/variant_construct.rs` — generic-variant
    ///          construction type-argument inference (task γ #4031).
    /// Severity: `Error` (set at the construction site in the variant checker).
    ///
    /// Emitted when payload-driven type-argument inference for a generic enum's
    /// variant construction binds the same type parameter to two different
    /// concrete types across the supplied payload fields, e.g. for
    /// `enum Pair<T> { Both { a: T, b: T } }`, constructing
    /// `Both { a: 1mm, b: 1N }` binds `T` to `Length` (from `a`) and to `Force`
    /// (from `b`) at a single construction site (PRD §5 D3 / INV-3). Detected by
    /// the reused `type_compat::unify` call returning `Err(TypeArgConflict)` —
    /// the same conservative single-pass machinery `FnTypeArgConflict` uses for
    /// generic function call-site inference (task 4231). When this fires, value
    /// assembly is suppressed (anti-cascade).
    ///
    /// The recursive form `Node { left: Leaf{value:1mm}, right: Leaf{value:1N} }`
    /// cannot fire this code: under D1 type erasure a constructed `Leaf{..}` has
    /// result type `Type::Enum("Tree")` with no type-arg slot, so unifying the
    /// declared `Tree<T>` field against it binds nothing for `T` (PRD §7.3 note).
    /// Canonical message form:
    /// `"type parameter '<param>' bound to both <existing> and <incoming>"`.
    ///
    /// See also: `VariantPayloadType` (a supplied field whose value type
    /// mismatches its declared — possibly type-parameter-substituted — type)
    /// and `FnTypeArgConflict` (the analogous call-site check for generic
    /// functions).
    ///
    /// The PRD-prose mnemonic for this code is `E_ENUM_TYPE_ARG_CONFLICT`
    /// (see `docs/prds/v0_6/generic-data-carrying-enums.md` §5 D3 / §7.3 / §9 G6).
    EnumTypeArgConflict,

    /// Origin: `crates/reify-compiler/src/recursion_guard.rs` — the shared
    /// depth cap enforced at both compiler expression-recursion entry points
    /// (`compile_expr_guarded_with_expected` in `expr.rs` and
    /// `compile_geometry_call` in `geometry.rs`, task #5337).
    ///
    /// Emitted as a `Severity::Error` when the live cross-function compile
    /// recursion depth exceeds `MAX_COMPILE_RECURSION_DEPTH`, i.e. an
    /// expression (typically deeply-nested boolean geometry such as
    /// `difference(difference(…), …)`) nests past the cap. Rather than
    /// recursing further — which would eventually overflow the compile
    /// thread's stack and SIGSEGV the whole process (uncatchable by an
    /// embedder's `catch_unwind`) — the compiler bails loudly: the expression
    /// site is poisoned (`Type::Error`, anti-cascade) / the geometry call
    /// returns `None`.
    ///
    /// Reporting cardinality: **at most one per outermost compile entry**.
    /// A wide node at the cap boundary fails every over-deep child, but only
    /// the first pushes this diagnostic — `recursion_guard` latches emission
    /// and re-arms when the recursion depth returns to 0 — so the error panel
    /// shows one error per over-deep top-level expression, not one per child.
    ///
    /// Canonical message form:
    /// `"E_EXPR_NESTING_TOO_DEEP: expression nests too deeply (exceeded <N> levels); bind intermediate results with \`let\` to reduce nesting depth"`.
    ///
    /// PRD-prose mnemonic: `E_EXPR_NESTING_TOO_DEEP` (severity convention:
    /// `E_*` → Error).
    /// Minting rationale: `DiagnosticCode` is `#[non_exhaustive]` with no
    /// exhaustive match-on-self and derives serde `Serialize`/`Deserialize`, so
    /// adding one variant is non-breaking for downstream consumers and it
    /// round-trips automatically (follows the `TraitRefinementChainTooDeep`
    /// too-deep precedent).
    ExpressionNestingTooDeep,
    /// Origin: every `arg_acceptance`-backed chokepoint, on BOTH sides of the
    /// eval/stdlib split. The original (task 5743) is
    /// `crates/reify-eval/src/geometry_ops.rs` — `eval_named_arg_length` (every
    /// LENGTH-semantic geometry arg: primitive/profile dimensions, pattern
    /// spacing, mirror-plane and circular-pattern axis origins), plus the two
    /// quiet-degrade readers `resolve_spec_arg` and `resolve_density_arg`.
    ///
    /// Since task 5791 the origin ALSO covers the reify-stdlib READER and FIELD
    /// surface: `reify_ir::arg_acceptance::accept_field` (the struct-field
    /// sibling of `accept_arg`), the reify-stdlib `diagnose` classifiers (the 8
    /// `*_diagnose` re-exports in `crates/reify-stdlib/src/lib.rs`), and the
    /// `ComputeOutcome::Failed { diagnostics, .. }` transport that carries them
    /// out. That widening is not speculative: the `bbox` arm at
    /// `crates/reify-stdlib/src/geometry.rs:1670-1681` (task 6081) has carried
    /// this code since 2026-08-27, which is the already-shipped counter-example
    /// proving the old eval-only line was too narrow.
    ///
    /// One code for one rejection REASON, across both surfaces — BINDING ruling
    /// A7 (Leo, 2026-08-30, esc-5791-3) and PRD
    /// `docs/prds/v0_6/dimension-checked-readers.md` §6 decision 1's
    /// RECONCILIATION block (landed b3ba3228f5). `ArgDimensionMismatch` is
    /// deliberately NOT minted.
    ///
    /// Canonical message form:
    /// `"{builtin}: {arg_name} argument expects {expected}, got {got}; {hint}"`
    ///
    /// The wording is owned SOLELY by
    /// `crates/reify-ir/src/arg_acceptance.rs`'s `ArgRejection::message` — producers
    /// attach this code, they never re-phrase the text. That single-owner rule is
    /// what lets the ANGLE (PRD 3) and reader (PRD 5) follow-ups inherit
    /// byte-identical diagnostics, and it is why the migration hint (e.g.
    /// ``"pass a dimensioned length such as `5mm`"``) lives on the `ArgSpec`
    /// rather than at any call site.
    ///
    /// Emitted when a builtin argument that carries a PHYSICAL DIMENSION by
    /// contract is given a bare/dimensionless number or a value of the wrong
    /// dimension. The hazard is the silent 1000x one: `Value::as_f64` reads a
    /// bare `12` as SI **metres**, so `box(12, ...)` is a 12-metre box, not a
    /// 12mm one.
    ///
    /// SEVERITY-NEUTRAL: this code pins the *reason*, not the *severity*. It
    /// rides `Severity::Error` at the op-failing chokepoint (`eval_named_arg_length`,
    /// whose `Err` makes `compile_geometry_op` drop the op), and deliberately
    /// keeps `Severity::Warning` at the two legacy quiet-degrade readers
    /// (`resolve_spec_arg` / `resolve_density_arg`), which return `None` and let
    /// the build continue. Promoting those two is a real exit-code change for
    /// `edges_at_height` / `geo_equiv` / `faces_by_normal` / the density ladder
    /// and is tracked as its own follow-up — do not "fix" the asymmetry by
    /// reading this doc as a severity contract.
    ///
    /// The PRD-prose mnemonic for this code is `E_DIMENSIONED_ARG_REJECTED`
    /// (see `docs/prds/v0_6/units-length-gate-completion.md`).
    ///
    /// Minting rationale (PRD Open Question 1, DECIDED HERE by task 5743):
    /// - Distinct from [`DimensionMismatch`], whose documented origin is
    ///   reify-compiler's binary-op / range-bounds sites and whose canonical form
    ///   `"dimension mismatch in {op}: {left} vs {right}"` is an OPERATOR-level
    ///   invariant (Add/Sub-specific), not a builtin parameter contract.
    /// - Distinct from [`ArgTypeMismatch`], which was the closer candidate and
    ///   was considered seriously — its own doc says its `{type_name}`
    ///   deliberately mirrors this runtime `ArgRejection::message` wording. It is
    ///   rejected because its documented Origin is the COMPILE layer
    ///   (`builtin_signatures` / conformance), and PRD decision D2 keeps compile
    ///   and eval as two first-class, independently observable layers: PRD leaf
    ///   eta will emit `ArgTypeMismatch` at the compile layer for these very same
    ///   argument positions, so sharing one code would make "which layer rejected
    ///   this?" unanswerable from the code alone.
    /// - ONE shared runtime code, not one per dimension: PRDs 3 (ANGLE) and 5
    ///   (readers) are chartered to reuse THIS variant and must NOT mint
    ///   per-dimension siblings.
    ///
    /// Cost of minting is near zero: `DiagnosticCode` is `#[non_exhaustive]`,
    /// has no `impl` block anywhere in the workspace (no `as_str`/`Display`/
    /// `FromStr`/exhaustive match-on-self), no exhaustiveness test, no docs
    /// registry, no `reify-audit` check and no mirrored GUI enum — so this is a
    /// one-variant addition that serde round-trips automatically (same
    /// non-breaking argument as `ExpressionNestingTooDeep` above).
    DimensionedArgRejected,
    /// Origin: the `dir(...)` builtin (docs/prds/v0_6/direction-typing.md
    /// C4/C11) when `reify_ir::direction::UnitVec3::from_vector` returns a
    /// `DirectionFault` — a zero, sub-floor or non-finite vector has no unit
    /// Direction.
    ///
    /// Runtime `Severity::Error`; the message embeds the
    /// `E_DegenerateDirection` mnemonic because the CLI does not print codes.
    /// Distinct from `DimensionedArgRejected` (the wrong-units fault).
    DegenerateDirection,
    /// Origin:
    /// `crates/reify-eval/src/tolerance_combine.rs::unenforced_representation_bound_diagnostic`
    /// — the single shared refusal builder, emitted from BOTH export surfaces:
    /// `reify build -o <file>` (`cmd_build`'s `-o` arm, `crates/reify-cli/src/main.rs`)
    /// and the occurrence-driven `Engine::build_outputs_with_result`
    /// (`crates/reify-eval/src/engine_build.rs`).
    ///
    /// Emitted as a `Severity::Error` when the module declares a
    /// `RepresentationWithin` bound that the export path cannot demonstrate it
    /// honours. The artifact is then **REFUSED** — no bytes are written and no
    /// pre-existing file at the destination is truncated — rather than written
    /// and reported successful, which is the failure described in PRD
    /// `docs/prds/v0_6/precision-nominal-representation-guarantee.md` §1.1
    /// (task **η** / C-SURFACE (2)). `Error` severity is load-bearing, not
    /// cosmetic: it is what `cmd_build`'s existing
    /// `diagnostics.iter().any(|d| d.severity == Severity::Error)` gate keys
    /// on, so the refusal exits non-zero with no new CLI exit logic
    /// (PRD INV-SF-2: "η rides `cmd_build`'s existing gate rather than adding a
    /// per-code bolt-on").
    ///
    /// The refusal is a STATIC module-shape decision taken before any deviation
    /// is measured, so it fires for any declared bound, achievable or not.
    /// Narrowing it to genuinely unachievable bounds is follow-on task **θ**,
    /// which is hard-blocked on task 6085 giving the export path a real
    /// tessellation-tolerance measurement (PRD §5 dependency table, §9 task θ).
    ///
    /// Canonical message form:
    /// `"E_REPR_BOUND_UNENFORCED_ON_EXPORT: <subject>: <bound> …"` — built by
    /// `unenforced_representation_bound_diagnostic` from
    /// `compute_representation_bounds`' subject → tightest-bound table, so every
    /// bounded subject is named in deterministic `BTreeMap` order.
    ///
    /// PRD-prose mnemonic: `E_REPR_BOUND_UNENFORCED_ON_EXPORT` (severity
    /// convention: `E_*` → Error). Its message-embedded twin is
    /// `reify_eval::E_REPR_BOUND_UNENFORCED_ON_EXPORT`, which exists because the
    /// CLI integration tests observe only captured stderr TEXT and have no
    /// access to this typed code.
    ///
    /// Minting rationale: `DiagnosticCode` is `#[non_exhaustive]`, has no
    /// exhaustive match-on-self anywhere in the workspace (the only `match self`
    /// arms in this file are on `Severity`), and derives feature-gated serde
    /// `Serialize`/`Deserialize` with `rename_all = "PascalCase"` — so adding one
    /// variant is non-breaking for downstream consumers and round-trips
    /// automatically (same non-breaking argument as `ExpressionNestingTooDeep`
    /// and `DimensionedArgRejected` above).
    RepresentationBoundUnenforcedOnExport,
    /// Origin: `crates/reify-eval/src/engine_eval.rs::Engine::eval_cached`
    /// (task **5240**) — the guarded-groups fall-through at the head of that
    /// function.
    ///
    /// Emitted as a `Severity::Warning` when `eval_cached` is handed a module
    /// whose templates carry a non-empty `guarded_groups` (a `where`-block).
    /// The incremental path cannot evaluate guarded cells, so it delegates
    /// wholesale to the cold `eval()` — which handles them correctly — and
    /// tags the delegation with this code.
    ///
    /// **This is an INTERNAL engine note, not a user fault.** Unlike every
    /// other eval-time diagnostic (circular let-binding, param-override
    /// mismatch, sub-component lookup failure, solver Infeasible/NoProgress),
    /// nothing about the user's source is wrong when it fires: the values
    /// returned are the correct cold-eval ones. It exists so a caller can tell
    /// "the incremental cache was bypassed for this call" from "the cache
    /// served everything" — the two are otherwise indistinguishable, because
    /// the bypass branch's `CacheStats` hit/miss/early-cutoff counters are all
    /// zero either way.
    ///
    /// Because it is not user-facing, `reify-lsp`'s eval-diagnostic merge
    /// (`crates/reify-lsp/src/diagnostics.rs::compute_diagnostics_with_state`)
    /// is the one consumer that deliberately DROPS it: every valid `.ri` file
    /// using `where` — including the shipped stdlib
    /// `crates/reify-compiler/stdlib/determinacy_purposes.ri` and
    /// `examples/m5_guarded_enum.ri` — would otherwise show a spurious editor
    /// warning that flickers in and out as the user types, depending on
    /// whether that keystroke took the warm path. That filter matches on this
    /// code, never on the message prose, so a copy-edit to the wording cannot
    /// silently re-open the leak.
    ///
    /// Minting rationale: same as `RepresentationBoundUnenforcedOnExport`
    /// above — `DiagnosticCode` is `#[non_exhaustive]` with no exhaustive
    /// match-on-self anywhere in the workspace, so adding one variant is
    /// non-breaking and round-trips through the feature-gated serde derives
    /// automatically.
    EvalCachedGuardedGroupsFallback,
    /// Origin: all FOUR `@optimized`-target-not-registered emission sites, and
    /// only those:
    ///   - `crates/reify-eval/src/engine_eval.rs::evaluate_params_and_lets_unified` (SOFT)
    ///   - `crates/reify-eval/src/engine_eval.rs::evaluate_let_bindings` (SOFT)
    ///   - `crates/reify-eval/src/engine_admin.rs::dispatch_compute_node` (HARD)
    ///   - `crates/reify-eval/src/engine_compute.rs::run_compute_dispatch` (HARD)
    ///
    /// Two canonical message forms, both single-sourced from
    /// `engine_compute.rs`'s `NO_TRAMPOLINE_STEM` and built by the constructor
    /// pair beside it (`Engine::soft_no_trampoline_diagnostic`, a method so the
    /// empty-registry predicate below is spelled exactly once /
    /// `hard_no_trampoline_diagnostic`):
    /// - SOFT: `"@optimized target \"<t>\": no registered compute trampoline (falling back to body-inlining)"`
    /// - HARD: `"@optimized target \"<t>\": no registered compute trampoline"`
    ///
    /// The clause is present only at the SOFT sites because body-inlining is
    /// what those two call sites actually go on to do; the HARD sites return
    /// `Err` and never inline, so claiming a fallback there would be false.
    ///
    /// SEVERITY POLICY (task 5311; RULING in
    /// `docs/prds/v0_6/check-diagnostic-truthfulness.md` D4). At the two SOFT
    /// sites the severity is conditioned on the engine's compute registry:
    /// `Severity::Warning` iff the registry is entirely EMPTY, `Severity::Error`
    /// otherwise. An empty registry means the *driver* declared a
    /// trampoline-free posture — `reify-lsp` constructs its engine without
    /// calling `register_compute_trampolines` — so the missing trampoline is
    /// expected, not a defect, and reporting it as an error is a loud/silent
    /// mismatch. A driver that registered SOME trampolines (`reify check`,
    /// `reify eval`, `reify build`: 19 production targets) and is still missing
    /// THIS one is a genuine defect, so the severity stays `Severity::Error`
    /// there and keeps gating those exit codes.
    /// At the two HARD sites the severity is UNCONDITIONALLY `Severity::Error`
    /// — see `hard_no_trampoline_diagnostic`'s rustdoc for why the predicate is
    /// inapplicable there on the merits.
    ///
    /// The CODE is PRESERVED across that severity flip, deliberately: it names
    /// the CAUSE, while the severity reports how much the caller's posture
    /// makes that cause matter. Downstream tooling and tests should therefore
    /// match on this code rather than on the severity or on message substrings
    /// (the `hex_wedge_mesh_diagnostic` precedent below does the same).
    ///
    /// SIDE EFFECT OF CARRYING A CODE AT ALL — worth knowing before editing
    /// either constructor. `reify-cli`'s `dedup_diagnostics` short-circuits on
    /// `code.is_some()`, and its `merge_build_diagnostics` keys on the code, so
    /// a CODED entry is exempt from within-list collapsing while an UNCODED one
    /// is not. Before this variant existed the diagnostic was uncoded, so two
    /// byte-identical copies from two `@optimized` call sites collapsed into
    /// ONE printed line on `cmd_check`'s realization sub-path; they now both
    /// survive, so the line count under `check` is per CALL SITE rather than
    /// per distinct message. Measured while `check`'s compute registry was
    /// still empty, on `examples/anisotropic_bar.ri`: two
    /// `solver::elastic_static` lines; on `examples/fdm_bracket.ri`: three
    /// lines over two distinct targets. That is the behaviour
    /// `dedup_diagnostics`' own rationale asks for — a coded entry's
    /// multiplicity is a per-callout fact, not re-run noise — and the
    /// coded-vs-uncoded split is pinned by `dedup_collapses_only_uncoded_entries`
    /// and `dedup_exempts_the_coded_missing_trampoline_pair` in
    /// `crates/reify-cli/src/check_verdict/d2_pass_ordering_tests.rs`.
    ///
    /// Minting rationale: `DiagnosticCode` is `#[non_exhaustive]`, carries no
    /// `VARIANT_COUNT` backstop, and is never matched exhaustively anywhere in
    /// the workspace, so adding one variant is purely additive and round-trips
    /// through the feature-gated serde derives automatically.
    NoRegisteredComputeTrampoline,
    /// Origin: the FEA load decode,
    /// `reify_eval::compute_targets::stdlib_inputs::loads::decode_loads`,
    /// surfaced through `InputDecodeError::into_failed`. It refuses a load
    /// whose kind no stdlib load declares, and a declared kind the solver path
    /// it decodes for (`LoadPath`) does not honour yet, naming the live task
    /// that owns honouring it there. The two kinds this code was minted for
    /// are stdlib-declared but honoured by no solver path yet: `TractionLoad`
    /// and `BodyForce` (`crates/reify-compiler/stdlib/fea_multi_case.ri`).
    ///
    /// Emitted at `Severity::Error`. Per PRD
    /// `docs/prds/v0_6/dimension-checked-readers.md` §6 decision 6, BOTH kinds
    /// self-identify in their own `.ri` comments as PLACEHOLDERS needing a
    /// type-surface extension this PRD does not own, so INV-SF-3 forbids the
    /// silent no-op and they get an explicit NAMED REJECTION rather than a
    /// wire-up. CONSTRUCTING a `TractionLoad`/`BodyForce` value stays legal —
    /// only passing one to a solver errors.
    ///
    /// Second origin, which widens the firing rule from FEA load kinds to any
    /// stdlib-input conformer kind a trampoline does not support:
    /// `reify_eval::compute_targets::stdlib_inputs::InputDecodeError::into_failed`,
    /// its `UnsupportedKind` arm (trampoline-decode α, task 8674). Its first
    /// producer is `transient_response`'s `ResolvedForcing::from_fields`
    /// (`crates/reify-eval/src/modal_ops.rs`), on a `ForcingFunction`
    /// conformer it has no sampler for.
    ///
    /// Canonical message form: `"{target}: {input}: unsupported kind '{kind}'"`
    /// (e.g. `"transient_response: ForcingFunction: unsupported kind
    /// 'MyForce'"`), followed, for a kind a solver path refuses, by
    /// `" on {path}; honouring it there is owned by #{task}"`.
    ///
    /// PRD-prose mnemonic: `E_FeaLoadKindUnsupported` (severity convention:
    /// `E_*` → Error).
    ///
    /// Minting rationale: `DiagnosticCode` is `#[non_exhaustive]` with no
    /// `impl` block anywhere in the workspace (no `as_str`/`Display`/`FromStr`/
    /// exhaustive match-on-self), no exhaustiveness test, no docs registry, no
    /// `reify-audit` check and no mirrored GUI enum
    /// (`crates/reify-lsp/src/convert.rs:435-459` is a deliberate 4-variant
    /// representative spread, not a census) — so this is a one-variant addition
    /// that is non-breaking for downstream consumers and round-trips through
    /// the feature-gated serde derives automatically (same measured argument as
    /// `DimensionedArgRejected` and `EvalCachedGuardedGroupsFallback` above).
    FeaLoadKindUnsupported,
    /// Origin:
    /// `reify_eval::compute_targets::stdlib_inputs::InputDecodeError::into_failed`
    /// (trampoline-decode α, task 8674), the one point where a compute
    /// trampoline's stdlib-input decode error becomes `ComputeOutcome::Failed`.
    ///
    /// Fires when a trampoline's stdlib input is not a structure
    /// (`NotAStructure`), lacks a declared non-`Option` field (`Missing`), or
    /// carries a value of the wrong shape for its position (`WrongShape`: not
    /// a list or vector, the wrong arity, a non-finite datum, a frame that
    /// does not decode, a Rust-minted payload element of the wrong variant or
    /// an `Undef` inside one, a zero direction, a negative count, a G-code
    /// toolpath that does not parse or lays no bead) or a scalar positional
    /// input that is not a number, or holds a value outside a string- or
    /// kind-typed position's closed set (`UnknownVariant`: an unknown
    /// `Support` type name, an unknown `PressureDirection` variant on a
    /// hand-built `PressureLoad`, an unknown `FDMProcess.infill_pattern`
    /// variant), naming the value and every supported spelling, or holds a
    /// value the shared datum decoder refuses at a `Direction`- or
    /// `Frame`-typed position (`DatumRefused`: e.g. a `Fixed` pressure
    /// direction whose `dir` is a raw vector).
    ///
    /// Ctor lowering fills every declared param, so a ctor-built value of the
    /// decoded structure never reaches the `Missing` arm. It is still
    /// reachable from a ctor-built value in one other way: a trait-typed
    /// position that falls back to a shape-based decoder the value does not
    /// fit. `solve_elastic_static`'s `material : ConstitutiveLaw` is one: a
    /// user `structure def MyLaw : ConstitutiveLaw { .. }` that is neither
    /// named anisotropic law falls back to the `ElasticMaterial` decoder and
    /// fails as `ElasticMaterial.youngs_modulus: missing`. Otherwise `Missing`
    /// fires only on hand-built `Value`s.
    ///
    /// Emitted at `Severity::Error`.
    ///
    /// Canonical message form: `"{target}: {input}[.{field}]: {reason}"`.
    ///
    /// Distinct from `DimensionedArgRejected` (the decode error's `Rejected`
    /// arm: every value a field's, component's or list entry's `ArgSpec`
    /// refuses, a wrong dimension or not a number at all; esc-5791-3, one
    /// code per reason) and from `FeaLoadKindUnsupported` (its
    /// `UnsupportedKind` arm).
    ComputeInputMalformed,
    /// Origin: `crates/reify-compiler/src/connect.rs::resolve_chain_endpoint`
    /// (spec §6.2 `chain` default-port inference).
    ///
    /// Canonical message:
    /// `"chain element '<name>' has no port usable as '<dir>'"` /
    /// `"chain element '<name>' has several ports usable as '<dir>' (…)"`.
    ///
    /// One code covers BOTH the zero- and several-candidate arms because they
    /// are one rule — "exactly one candidate port in this role" — and a reader
    /// acting on either takes the same remedy (name the port explicitly on
    /// that element). Splitting them would make the code a restatement of the
    /// message text rather than of the rule.
    ///
    /// PRD-prose mnemonic: `E_ChainPortNotUnique` (severity convention:
    /// `E_*` → Error).
    ChainPortNotUnique,
    /// Origin: `crates/reify-compiler/src/connect.rs::denotes_one_occurrence`
    /// (spec §6.2 "a chain element must denote exactly one occurrence").
    ///
    /// Canonical message: `"chain element '<name>' names a whole collection,
    /// not one occurrence; chain its elements, e.g. 'forall v in <name>: chain
    /// v -> ...'"`.
    ///
    /// Distinct from `ChainPortNotUnique`: the element's port may well be
    /// unique — the defect is that the name denotes N occurrences, so the
    /// inferred port belongs to none of them. The remedies differ too (index
    /// the element or go through `forall`, rather than dot a port onto it).
    ///
    /// PRD-prose mnemonic: `E_ChainElementNotAnOccurrence` (severity
    /// convention: `E_*` → Error).
    ChainElementNotAnOccurrence,
    /// Origin: `crates/reify-compiler/src/connect.rs::check_connect_endpoints`
    /// (a connect endpoint must denote one occurrence).
    ///
    /// Canonical message: `"connect endpoint '<name>' names a whole
    /// collection, not one occurrence; connect its elements, e.g. 'forall v in
    /// <sub>: connect v.<member> ...'"`.
    ///
    /// Distinct from `ChainElementNotAnOccurrence`: the same rule, but at the
    /// `connect` entry point, where the endpoint dots a member onto the
    /// collection (`vents.outlet`) and the remedy is a per-element `connect`.
    /// The connect is refused, so no connection is compiled for it.
    ///
    /// The second output, `reify-eval-source`, refuses the same shape (a
    /// collection with no element) as `ConnectEndNotAPort`.
    ///
    /// PRD-prose mnemonic: `E_ConnectEndpointNotAnOccurrence` (severity
    /// convention: `E_*` → Error).
    ConnectEndpointNotAnOccurrence,
    /// Origin: `crates/reify-compiler/src/connect.rs::compile_frame_alignment`
    /// (introduced by #5419, DIC ε; INV-SF-4).
    ///
    /// A connect's frame alignment is refused, and not generated, only when
    /// `reify_ir::StructuralReason::prove` proves it undefined on every run;
    /// the proven class is stated there.
    ///
    /// Canonical message prefix: `"E_CONSTRAINT_INERT: the frame alignment
    /// <label> this connect would generate can never be verified"`.
    ///
    /// PRD-prose mnemonic: `E_CONSTRAINT_INERT` (severity convention:
    /// `E_*` → Error).
    ConstraintInert,
    /// Origin: `crates/reify-compiler/src/geometry_list.rs::push_element_cap_error`
    /// (task #5385, geometry-list lets). One code for both emitters of the cap:
    /// the declaring geometry-list let, and an inline list passed straight to
    /// `union_all`/`intersection_all` — same condition, two places.
    ///
    /// Emitted at COMPILE time when a geometry list literal or a
    /// `generate(n, |i| <geometry>)` would unroll to more than
    /// `GEOMETRY_LIST_MAX_ELEMENTS` (256) elements. Each element becomes its own
    /// `RealizationDecl`, so the cap bounds the kernel work one list can mint.
    ///
    /// Canonical message:
    /// `"<subject> is limited to 256 geometry elements, but this one has <count>"`,
    /// where `<subject>` is `"a geometry list literal"` or
    /// `"generate() with a geometry-producing lambda"`.
    ///
    /// Severity: Error.
    ///
    /// Minting rationale (for this variant and the five `GeometryList*`
    /// variants below it): `DiagnosticCode` is `#[non_exhaustive]` with no
    /// exhaustive match-on-self, so adding variants is non-breaking for
    /// downstream consumers (follows the `GenerateNegativeCount` precedent). The
    /// six are separate codes because they are separate conditions with
    /// separate remedies; collapsing any of them would push a consumer that
    /// must tell them apart back onto message text.
    GeometryListTooManyElements,
    /// Origin: `crates/reify-compiler/src/geometry_list.rs::diagnose_unsupported_geometry_list`
    /// (task #5385).
    ///
    /// Emitted at COMPILE time for a let bound to `generate(<count>, |i|
    /// <geometry>)` whose count is not a non-negative `Int` LITERAL: each
    /// element becomes its own compile-time `RealizationDecl`, so the element
    /// count must be known when compiling. Distinct from
    /// `GenerateNegativeCount`, which is an EVAL-time check on a negative count
    /// VALUE for any `generate`, and fires only for a geometry-producing lambda
    /// — a scalar `generate` keeps accepting a computed count.
    ///
    /// Canonical message: `"generate() with a geometry-producing lambda
    /// requires a literal non-negative Int count"`.
    ///
    /// Severity: Error.
    GeometryListNonLiteralCount,
    /// Origin: `crates/reify-compiler/src/geometry_list.rs::diagnose_unsupported_geometry_list`
    /// (task #5385).
    ///
    /// Emitted at COMPILE time for a let bound to a list literal whose elements
    /// mix geometry and non-geometry expressions; the label anchors the first
    /// non-geometry element. Distinct from `CollectionLiteralKindMismatch`,
    /// which compares a literal's collection KIND (list/set/map) against an
    /// annotation rather than the kinds of its elements.
    ///
    /// Canonical message: `"list literal mixes geometry and non-geometry
    /// elements; a geometry list must contain only geometry expressions"`.
    ///
    /// Severity: Error.
    GeometryListMixedElements,
    /// Origin: `crates/reify-compiler/src/geometry_boolean.rs::compile_boolean_op`
    /// (task #5385), the single-argument `union_all`/`intersection_all` fold.
    ///
    /// Emitted at COMPILE time when the fold's sole argument is a geometry list
    /// that unrolls to ZERO elements, so there is no operand to fold.
    ///
    /// Canonical message: `"<op>() over an empty geometry list has nothing to
    /// fold; it needs at least one element"`.
    ///
    /// Severity: Error.
    GeometryListFoldEmpty,
    /// Origin: `crates/reify-compiler/src/geometry_boolean.rs::compile_boolean_op`
    /// (task #5385), the single-argument `union_all`/`intersection_all` fold.
    ///
    /// Emitted at COMPILE time when the fold's sole argument IS a collection,
    /// but not a statically unrollable geometry list — its elements are not
    /// geometry, or it cannot be unrolled at compile time. A single argument
    /// that is not a collection at all is NOT this code: it keeps the ordinary
    /// "expects at least 2 arguments" arity error.
    ///
    /// Canonical message: `"<op>()'s single argument must be a geometry list
    /// (a list literal of geometry, or generate(<literal>, |i| <geometry>))"`.
    ///
    /// Severity: Error.
    GeometryListFoldArgNotGeometry,
    /// Origin: `crates/reify-compiler/src/geometry_boolean.rs::compile_boolean_op`
    /// (task #5385), the multi-argument `union_all`/`intersection_all` form.
    ///
    /// Emitted at COMPILE time when a geometry list is passed ALONGSIDE other
    /// arguments. A geometry list is folded only as the sole argument, so the
    /// mixed call is rejected rather than treating the list as one operand.
    ///
    /// Canonical message: `"<op>() takes a geometry list only as its SOLE
    /// argument; fold this list on its own, or write out its elements alongside
    /// the other arguments"`.
    ///
    /// Severity: Error.
    GeometryListFoldMixedArgs,
    /// Origin: `crates/reify-compiler/src/geometry_operand.rs` (task #5425,
    /// PRD `docs/prds/v0_6/uniform-member-access.md` §5 C2), rendered for
    /// both geometry-position consumers: boolean operands
    /// (`geometry_boolean.rs`) and the geometry slots of every other geometry
    /// op (`geometry.rs`).
    ///
    /// Emitted at COMPILE time when an operand in a geometry position is
    /// statically NOT `Geometry`. When the operand is a structure instance the
    /// diagnostic's `candidates` list that structure's Geometry-typed members.
    ///
    /// Canonical message: `"<op>() argument <n> must be a geometry
    /// expression, found <Type>"`; a role-labelled slot names its role,
    /// `"<op>() <role> (argument <n>) must be a geometry expression, found
    /// <Type>"`. An operand whose type is not statically known is
    /// `GeometryOperandUntyped` instead.
    ///
    /// Severity: Error.
    GeometryOperandNotGeometry,
    /// Origin: `crates/reify-compiler/src/geometry_operand.rs` (task #5425,
    /// PRD `docs/prds/v0_6/uniform-member-access.md` §5 C2), rendered for
    /// both geometry-position consumers, like `GeometryOperandNotGeometry`.
    ///
    /// Emitted at COMPILE time when an operand in a geometry position has no
    /// static type verdict (an unknown callee, a trait-typed value, a path the
    /// member resolver cannot type), did not lower as geometry, and no other
    /// reporter said why. A poisoned operand never draws it: its poisoner
    /// already reported the defect. Distinct from `GeometryOperandNotGeometry`: no type
    /// was found, so none is named; a `Geometry`-typed operand never draws it.
    ///
    /// Canonical message: `"<op>() argument <n> must be a geometry
    /// expression"`; a role-labelled slot names its role, as above.
    ///
    /// Severity: Error.
    GeometryOperandUntyped,
    /// Origin: `crates/reify-compiler/src/geometry_operand.rs` (task #5425,
    /// PRD `docs/prds/v0_6/uniform-member-access.md` §5 C2).
    ///
    /// Emitted at COMPILE time when an operand in a geometry position IS
    /// `Geometry`-typed but has no geometry-position lowering yet: a geometry
    /// member reached through nested subs, a call to a user function returning
    /// `Geometry`, or a `Geometry`-typed value with no realization behind it.
    /// Distinct from `GeometryOperandNotGeometry`: the operand's type is right.
    ///
    /// Canonical message: `"<op>() argument <n>: <what> cannot be used in a
    /// geometry position yet"`.
    ///
    /// Severity: Error.
    GeometryOperandUnsupported,
    /// Origin: `crates/reify-compiler/src/module_dag.rs::ModuleDag::compile_module`
    /// (task #5516, PRD resolution-unification I2).
    ///
    /// Emitted when a DAG-walked (imported) module fails to parse; one per
    /// parse error. The entry still compiles, so the failure surfaces on the
    /// importing entry, attributed to the imported file.
    ///
    /// Canonical message: `"parse error in imported module '<key>' at
    /// <path>:<line>:<col>: <message>"`.
    ///
    /// Severity: Error.
    ImportedModuleParseError,
    /// Origin: `crates/reify-compiler/src/expr.rs::later_declared_structure_error`
    /// (task #5494, PRD stdlib-namespace D-8).
    ///
    /// Emitted at COMPILE time when a free fn's body or param default uses the
    /// template of a module-local `structure def` that is declared BELOW the fn
    /// — by constructing it (`Foo()`) or by member access on a param typed as it
    /// (`m.x`). Fn bodies compile in source order, interleaved with structure
    /// templates, so a fn may use a same-module structure's template only if the
    /// `structure def` is declared above the fn. The fix-it is to move it.
    ///
    /// Canonical message: `"structure '<Name>' is declared after this function;
    /// move `structure def <Name>` above it"`.
    ///
    /// Severity: Error.
    StructureDeclaredAfterFunction,
    /// Origin: `crates/reify-compiler/src/expr.rs::pending_default_error`
    /// (task #5494, PRD stdlib-namespace D-8).
    ///
    /// Emitted at COMPILE time when a call omits a defaulted arg of a
    /// same-module fn overload whose default uses a same-module structure, from
    /// a site that compiles before that fn's slot in the source-order pass (a
    /// field, a trait-static fn body, an ambient default, or a structure
    /// declared above the fn). Such a default only exists once the structure's
    /// template does, so only free fns and structures declared below the fn may
    /// omit it; fields, trait-static fns and ambient defaults never can.
    ///
    /// Canonical message: `"function '<fn>' param '<param>' default is not
    /// available here: it uses a same-module structure, so only free fns and
    /// structures declared below `fn <fn>` may omit it; fields, trait-static
    /// fns and ambient defaults must pass it explicitly"`.
    ///
    /// Severity: Error.
    FnDefaultNotYetAvailable,
    /// Origin: `crates/reify-compiler/src/compile_builder/entities_phase.rs::fn_tables_misaligned`
    /// (task #5494).
    ///
    /// INTERNAL COMPILER ERROR. The unified source-order pass found a `fn`
    /// declaration whose per-fn records (resolved signature, param-default
    /// outcome, or call-table signature stub, all indexed by declaration order)
    /// describe a different fn. Reported instead of silently skipping the fn's
    /// body or swapping the wrong call-table slot.
    ///
    /// Canonical message: `"internal compiler error: fn '<fn>' (fn declaration
    /// #<i>) does not match <record>; <consequence>"`.
    ///
    /// Severity: Error.
    FnDeclTablesMisaligned,
    /// Origin: `gui/src-tauri/src/engine.rs::unanchored_import_warning`, the GUI's
    /// buffer-only compile (task #5519, PRD resolution-unification D-10).
    ///
    /// Emitted when a compile with no file anchor (GUI `load_from_source`, or
    /// `update_source` before any `load_file`) contains imports a file-backed
    /// compile would follow, which it therefore cannot resolve. One per buffer,
    /// naming every such import, located at the first.
    ///
    /// Canonical message: `"import \"<a>\", \"<b>\" not resolved: imports
    /// require a file-backed buffer — open the .ri file to resolve them"`.
    ///
    /// Severity: Warning.
    ImportRequiresFileBackedBuffer,
    /// Origin: `crates/reify-stdlib/src/trajectory/trampoline.rs::ShapeInputFault::to_error`
    /// (the `UncoveredJoint` arm), task #6941.
    ///
    /// Emitted when a TOTS-arm profile joint has no `actuator_limits`
    /// `JointLimit` bounding it: the field is absent, the list is empty, or the
    /// only limits are on other joints. The solver never substitutes a default
    /// bound.
    ///
    /// Canonical message: `"<builtin>: actuator_limits has no entry for profile
    /// joint <j>; a TOTS shaper solves only the joints an actuator limit
    /// bounds"`.
    ///
    /// Severity: Error.
    ///
    /// Distinct from [`Self::DimensionedArgRejected`]: a missing bound, not a
    /// wrong-dimension field (one code per rejection reason).
    TotsJointUncovered,
    /// Origins: `crates/reify-compiler/src/conformance/sub_component_validation.rs`
    /// at check time and the `reify-eval` evaluation-graph build at eval time
    /// (task #5523, PRD resolution-unification boundary #15; PRD prose
    /// `E_UNKNOWN_SUB_STRUCTURE`). Both build it through
    /// `SubComponentDecl::unknown_structure_diagnostic`.
    ///
    /// Emitted when a `sub`'s structure (a keyed sub's element structure) names
    /// no template the declaring module's definition environment can see: its
    /// own, a direct import's `pub` ones, or the stdlib's.
    ///
    /// Canonical message: `"sub-component \"<sub>\" references unknown
    /// structure \"<structure>\""`.
    ///
    /// Severity: Error.
    UnknownSubStructure,
    /// Origin: `crates/reify-compiler/src/compile_builder/pre_pass.rs::module_path_decl_diag`
    /// (task #6953, PRD resolution-unification ξ, boundary #16; spec §7.1; PRD
    /// prose `E_MODULE_PATH_MISMATCH`).
    ///
    /// Emitted when a module's top-of-file `module` declaration names a path
    /// other than the one its location gives it, for every module a program or
    /// DAG compiles: the entry, each import unit (re-homed onto the entry,
    /// prefixed with the imported file's path) and the stdlib build. The
    /// message names the declaration that fixes it.
    ///
    /// Canonical message: ``"E_MODULE_PATH_MISMATCH: declared module path
    /// '<declared>' does not match expected path '<expected>' (<origin>);
    /// declare `module <expected>` instead (spec §7.1)"``.
    ///
    /// Severity: Error.
    ModulePathMismatch,
    /// Origin: `crates/reify-compiler/src/compile_builder/pre_pass.rs::module_path_decl_diag`
    /// (task #6953, PRD resolution-unification ξ, boundary #16; spec §7.1; PRD
    /// prose `W_MODULE_DECL_MISSING`).
    ///
    /// Emitted when a module has no top-of-file `module` declaration, for
    /// every module a program or DAG compiles: the entry, each import unit
    /// (re-homed onto the entry, prefixed with the imported file's path) and
    /// the stdlib build. The message names the declaration to add.
    ///
    /// Canonical message: ``"W_MODULE_DECL_MISSING: file has no top-of-file
    /// `module` declaration; expected `module <expected>` (spec §7.1)"``.
    ///
    /// Severity: Warning.
    ModuleDeclMissing,
    /// Origin: the existing compile, `reify-compiler`, at a `purpose Name(args)`
    /// member line (docs/prds/instances-on-the-core.md, decision D5).
    ///
    /// Emitted when a source applies a purpose. The parser is shared, so the
    /// line parses for the existing compile too, which does not check it; an
    /// error, not a warning, so a file that applies a purpose cannot pass
    /// `check` with the purpose unchecked.
    ///
    /// Canonical message: ``"applying purpose `<name>` needs the new evaluation
    /// engine, and this compile does not check it"``.
    ///
    /// Severity: Error.
    PurposeApplicationNeedsNewEngine,
    /// Origin: the existing compile, `reify-compiler`, at a statement-form
    /// `forall` block (`crates/reify-compiler/src/forall_elaborate.rs`).
    ///
    /// Emitted when a `forall` block, with a constraint or a connect body,
    /// ranges over a set, which this engine does not elaborate per element
    /// yet; an error, not a warning, so a file with such a block cannot pass
    /// `check` with the block unchecked.
    ///
    /// Canonical message: ``"`forall <var>` in `<structure>` ranges over a
    /// set, and this engine does not evaluate a `forall` block over a set yet,
    /// so <consequence>"``, where a constraint block adds ``"; write it as
    /// `constraint forall <var> in <set>: <condition>`, which this engine does
    /// evaluate"``.
    ///
    /// Severity: Error.
    ForallBlockOverSetNeedsNewEngine,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7).
    ///
    /// Emitted when a `minimize` or `maximize` is written inside a purpose's
    /// body: a purpose decides nothing.
    ///
    /// Canonical message: ``"an objective inside purpose `<purpose>`; write it in
    /// the definition"``.
    ///
    /// Severity: Error.
    ObjectiveInPurpose,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D13 item 22).
    ///
    /// Emitted when an `auto` is written inside a purpose's body: like an
    /// objective, it would make the purpose decide something.
    ///
    /// Canonical message: ``"`auto` inside purpose `<purpose>`; write it in the
    /// definition"``.
    ///
    /// Severity: Error.
    AutoInPurpose,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7; design 15.2).
    ///
    /// Emitted at a purpose's declaration for a parameter of kind Constraint
    /// or Field.
    ///
    /// Canonical message: ``"a purpose's parameter may not be of kind <kind>"``.
    ///
    /// Severity: Error.
    PurposeParameterKindRefused,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decisions D2 and D10(e)).
    ///
    /// Emitted when the argument to a purpose's subject parameter does not
    /// name an instance: a value held in a cell, a whole collection, or an
    /// element whose index or key is not a literal. A subject that is not
    /// there to be named is `StructureMemberNotFound`.
    ///
    /// Canonical message: ``"a purpose's subject must name an instance (`self`,
    /// or a sub or element below it), not a value held in a cell; write `sub
    /// <name> : <Structure>`"``.
    ///
    /// Severity: Error.
    PurposeSubjectNotAnInstance,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D2; decision D13 item 23).
    ///
    /// Emitted when a `purpose Name(args)` line is written in a sub's braces,
    /// in a purpose's body or in a trait. In the braces `self` is the parent,
    /// so nothing there names the sub's instance; the message says to write
    /// the line in the parent with the sub as its subject.
    ///
    /// Canonical message: ``"a purpose applied in the braces of `<sub>`; write
    /// `purpose <name>(self.<sub>)` in `<Parent>`"``.
    ///
    /// Severity: Error.
    PurposeApplicationMisplaced,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D9).
    ///
    /// Emitted when a `purpose Name(args)` line names no purpose in scope. A
    /// subject that is not there to be named is `StructureMemberNotFound`.
    ///
    /// Canonical message: ``"unknown purpose `<name>`"``.
    ///
    /// Severity: Error.
    UnknownPurpose,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D9).
    ///
    /// Emitted when a `purpose Name(args)` line gives no argument for a
    /// parameter of the purpose that has no default. A subject that is not
    /// there to be named is `StructureMemberNotFound`.
    ///
    /// Canonical message: ``"purpose `<name>` is applied without its parameter
    /// `<parameter>`"``.
    ///
    /// Severity: Error.
    PurposeArgumentMissing,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D9).
    ///
    /// Emitted when a `purpose Name(args)` line gives an argument the purpose
    /// has no parameter for. A subject that is not there to be named is
    /// `StructureMemberNotFound`.
    ///
    /// Canonical message: ``"purpose `<name>` has no parameter `<parameter>`"``.
    ///
    /// Severity: Error.
    PurposeArgumentUnknown,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7; design decision 9).
    ///
    /// Emitted when an end of a `connect` is not a place: a value held in a
    /// cell rather than a port of this instance or of one of its subs or
    /// elements.
    ///
    /// Canonical message: ``"a connect end must be a port of this instance or of
    /// one of its subs or elements; `<end>` is a value held in a cell, write it
    /// as a sub"``.
    ///
    /// Severity: Error.
    ConnectEndNotAPlace,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.2; section 15 item 7).
    ///
    /// Emitted when an end of a `connect` written in a sub's braces is
    /// reached through the writer, `self`: it is then a port of a sibling of
    /// the sub or of the writer, not of the sub's instance or of one of its
    /// subs or elements.
    ///
    /// Canonical message: ``"a connect written in the braces of `<sub>` must
    /// join ports of `<sub>` or of its subs or elements; `<end>` is reached
    /// through `self`; write the connect in `<Parent>`"``.
    ///
    /// Severity: Error.
    ConnectEndOutsideDeclarer,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.2; design decision 9).
    ///
    /// Emitted when an end of a `connect` names a place, or a member of one,
    /// that is not a port: a sub or element written without its port, a
    /// member of a port, or a member of a sub's definition that is not a
    /// port. An end rooted at a value held in a cell is
    /// `ConnectEndNotAPlace`.
    ///
    /// Canonical message: ``"a connect end must be a port of this instance or of
    /// one of its subs or elements; `<end>` is <what it is>, not a port"``.
    ///
    /// Severity: Error.
    ConnectEndNotAPort,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7).
    ///
    /// Emitted when a guard's condition reads the very member it guards. A
    /// guard that reads some other guarded member compiles (decision D13
    /// item 5).
    ///
    /// Canonical message: ``"the guard of `<member>` reads `<member>`"``.
    ///
    /// Severity: Error.
    GuardReadsGuardedMember,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D13 item 13).
    ///
    /// Emitted for a single sub that has no guard of its own and none
    /// enclosing it, and whose definition reaches its declarer through sub
    /// edges: recursion with no guard never ends.
    ///
    /// Canonical message: ``"recursive sub `<sub>` has no termination
    /// condition: add a where clause (e.g., `where n > 0`)"``.
    ///
    /// Severity: Error.
    RecursiveSubWithoutGuard,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7; rule E; decision D13
    /// item 6).
    ///
    /// Emitted when one name is declared, under different guards, as
    /// different kinds of member: a collection and a single sub, or a `let`
    /// and a sub. Two declarations of one kind present at once are a failure
    /// at run time, not this error.
    ///
    /// Canonical message: ``"`<name>` is declared as a <kind> and as a <kind>;
    /// declarations of one name must give the same kind of member"``.
    ///
    /// Severity: Error.
    OneNameDifferentMemberKinds,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7; rule E; Leo's ruling
    /// esc-10648-3).
    ///
    /// Emitted when one name is declared twice in the same context: in one
    /// guarded block, under guards whose conditions are the same expression
    /// once compiled (for nested guards, the whole chain), or with no guard.
    /// Declarations under different conditions compile, and rule E answers
    /// which is present at run time.
    ///
    /// Canonical message: ``"`<name>` is declared twice under the same guards;
    /// declare it once, or under guards whose conditions differ"``.
    ///
    /// Severity: Error.
    OneNameDeclaredTwiceInOneContext,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7; design decision 10).
    ///
    /// Emitted when a collection's count reads the collection's own elements,
    /// which exist only once the count is known.
    ///
    /// Canonical message: ``"the count of `<collection>` reads its own elements;
    /// write `let proto = <Structure>()` and read `proto.<member>`"``.
    ///
    /// Severity: Error.
    CollectionCountReadsOwnElements,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7; design 6.3 and
    /// design decision 5).
    ///
    /// Emitted when an `auto` is written where it is not evaluated exactly
    /// once: in an arm of an `if` or a `match`, a lambda, a function body or a
    /// quantifier's body. An `auto` passed as a function-call argument is
    /// `AutoNotAtBindingSite`.
    ///
    /// Canonical message: ``"`auto` inside <place>; <fix>"``, e.g. ``"`auto`
    /// inside a function body; write `let u : Length = auto` outside it and
    /// pass `u` in"``.
    ///
    /// Severity: Error.
    AutoNotEvaluatedOnce,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7; decision D13 item 21).
    ///
    /// Emitted for `let x : T = auto` written in a sub's braces, and for an
    /// `auto` as a constructor argument in a member written there. The `auto`
    /// is in the parent's text and the member would be the sub's, so it has
    /// no single owner.
    ///
    /// Canonical message: ``"`auto` in a `let` in the braces of `<sub>`; write
    /// `let <name> : <Type> = auto` in `<Parent>` and pass it"``.
    ///
    /// Severity: Error.
    AutoInSubBraces,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7, the table of what a
    /// sub's braces may hold).
    ///
    /// Emitted for a `fn`, a `meta`, a `match` with declarations or a
    /// `sketch` written in a sub's braces. A `param`, `port` or `sub` there is
    /// `SpecializationForbiddenDecl`, which covers only those three.
    ///
    /// Canonical message: ``"a `<form>` cannot be written in the braces of
    /// `<sub>`"``.
    ///
    /// Severity: Error.
    MemberFormForbiddenInBraces,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D10(f)).
    ///
    /// Emitted when a `let` written in a sub's braces is read from anywhere
    /// but the other members written in those braces.
    ///
    /// Canonical message: ``"`<name>` is a `let` written in the braces of
    /// `<sub>` and can be read only there; write the `let` in `<Parent>`"``.
    ///
    /// Severity: Error.
    BracesLetReadFromOutside,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D10(f)).
    ///
    /// Emitted when a `let` written in a sub's braces repeats the name of a
    /// member of the sub's definition. The message names both declarations.
    ///
    /// Canonical message: ``"`<name>` is declared twice for `<sub>`, by
    /// `<Structure>` and in the braces of `<sub>`"``.
    ///
    /// Severity: Error.
    BracesLetRepeatsDefinitionMember,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7; decision D13 item 14).
    ///
    /// Emitted when a `let` that is not `pub` is read from another
    /// definition's text: through a sub, through a value, from a sub's braces
    /// or from a purpose's body, which are all another definition's text.
    ///
    /// Canonical message: ``"`<reader>` reads `<name>`, a `let` of
    /// `<Structure>` that is not `pub`"``.
    ///
    /// Severity: Error.
    PrivateLetReadFromAnotherDefinition,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D13 item 2).
    ///
    /// Emitted when no count constraint (`xs.count == n`) gives a
    /// collection's count.
    ///
    /// Canonical message: ``"nothing gives the count of `<collection>`; write
    /// `constraint self.<collection>.count == <n>`"``.
    ///
    /// Severity: Error.
    CollectionCountHasNoSource,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, decision D13 item 2).
    ///
    /// Emitted when more than one count constraint (`xs.count == n`) present
    /// at once gives a collection's count.
    ///
    /// Canonical message: ``"the count of `<collection>` is given by more than
    /// one count constraint; keep one"``.
    ///
    /// Severity: Error.
    CollectionCountHasSeveralSources,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, design 6.3).
    ///
    /// Emitted for `let x = auto` with no declared type. The existing compile
    /// reports the same error with no code, in
    /// `crates/reify-compiler/src/member_cell_decls.rs::resolve_auto_let_cell_type`,
    /// and that site is not changed.
    ///
    /// Canonical message: ``"`let <name> = auto` needs a type, as in `let
    /// <name> : Length = auto`"``.
    ///
    /// Severity: Error.
    UntypedAutoLet,
    /// Origin: `crates/reify-compiler/src/expr.rs`, `compile_expr`'s
    /// geometry-query arm, through
    /// `crates/reify-compiler/src/geometry_query_hoist.rs::unhoisted_query_error`.
    ///
    /// Emitted, in the existing compile mode only, for a whole-handle geometry
    /// query (`volume`/`area`/`centroid`/`bounding_box`) whose argument is an
    /// inline geometry-constructing call the entity's hoist could not lift
    /// into a realized `let`. The hoist lifts only from the `let` values,
    /// `param` defaults and `constraint` predicates of a structure's body and
    /// of its guarded groups, and from its top-level constraint-def
    /// instantiations, outside binder scopes
    /// (`crates/reify-compiler/src/geometry_query_hoist.rs::hoist_scan_expr`).
    /// Every other position is refused: a binder-scoped position, a `forall`
    /// body, a purpose body, and any other expression of a structure's body,
    /// such as a `minimize`/`maximize` objective, a `sub` argument, a group
    /// guard or a member's `where` condition. Within the lifted slots too, an
    /// inline argument that reads a conditionally declared name, as
    /// `crates/reify-compiler/src/geometry_query_hoist.rs::conditionally_declared_names`
    /// defines one, is never lifted, because the lifted `let` is
    /// unconditional. Such a query could only ever evaluate Indeterminate. A
    /// query over a named geometry (a `let`, a subject path) is never refused.
    ///
    /// Canonical message: ``"the inline geometry argument of `<query>` is
    /// never realized in this position, so `<query>` can never be evaluated
    /// here …; declare the geometry as a `let` of the structure, outside any
    /// guarded group or `where` clause and reading only unconditionally
    /// declared names, and query that name"``.
    ///
    /// Severity: Error.
    InlineGeometryQueryNotHoisted,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.2).
    ///
    /// Emitted when a structure or occurrence definition repeats the name of
    /// an earlier one in the same module. The earlier definition is listed and
    /// the repeat is not.
    ///
    /// Canonical message: ``"`<Name>` is defined more than once in this
    /// module"``, with a label at the repeat ("defined again here") and one at
    /// the first definition ("first defined here").
    ///
    /// Severity: Error.
    DuplicateDefinition,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.2).
    ///
    /// Emitted when a constraint's expression is typed neither `Bool` nor the
    /// poison `Error`, unless the expression is itself a call the expression
    /// compiler typed by guess and reported; `UnitScope::verdict` in
    /// `reify-eval-source` (`src/unit.rs`) holds the rule. The constraint has
    /// no unit.
    ///
    /// Canonical message: ``"a constraint must be a `Bool`, but this
    /// expression is a `<type>`"``, labelled at the expression.
    ///
    /// Severity: Error.
    ConstraintExpressionNotBool,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/solve-on-the-core.md, section 5.7 and decision D14).
    ///
    /// Emitted for `auto(free)` written for a value: a `param` default, a
    /// `let`'s value, an assignment in a sub's braces or a keyed entry's, a
    /// named argument of a call or of a sub, or a connect parameter. A type
    /// argument written `auto(free)` and a placement `at auto(free)` are not
    /// refused. An `auto(free)` inside a purpose's body is not given this
    /// code: the purpose rules refuse every `auto` there (`AutoInPurpose`).
    /// The existing compile accepts the form, and it is not changed.
    ///
    /// Canonical message: ``"`auto(free)` is not accepted for a value; write
    /// `auto`, and where several values are equally good, add a constraint or
    /// an objective that leaves one"``, labelled at the `auto(free)`.
    ///
    /// Severity: Error.
    FreeAutoOnValue,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/solve-on-the-core.md, section 5.7 and decision D14).
    ///
    /// Emitted for a `minimize` or `maximize` whose expression is a call of
    /// `cost_robustness_tradeoff`, recognised by name: a cost objective is an
    /// objective like any other, and a margin is written as a constraint
    /// where it is wanted. An objective inside a purpose's body is not given
    /// this code: the purpose rules refuse every objective there
    /// (`ObjectiveInPurpose`). The existing compile still accepts the form
    /// under `minimize`, and it is not changed.
    ///
    /// Canonical message: ``"`cost_robustness_tradeoff` is not accepted;
    /// write the cost itself as the objective, and any margin as a constraint
    /// where it is wanted"``, labelled at the objective.
    ///
    /// Severity: Error.
    CostRobustnessTradeoffNotAccepted,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/instances-on-the-core.md, section 5.7, the table of what a
    /// sub's braces may hold, row `name = expr`; decision D10(g) for the call
    /// form).
    ///
    /// Emitted for each argument a single sub or a keyed entry writes, in a
    /// sub's call form or in the braces, guarded or not, that names no
    /// parameter of the instance's definition: a name the definition does not
    /// declare, or one it declares as a member that is no `param` (a `let`, a
    /// typed `let` written `auto` included, a sub, a port). A parameter
    /// declared under a guard is a parameter: an argument to it where it is
    /// absent is the verdict on arguments' to answer (D10(a)). An unknown
    /// named argument of a constructor call is `CtorUnknownField`, and of a
    /// purpose line `PurposeArgumentUnknown`.
    ///
    /// Canonical message: ``"the sub `<sub>` gives an argument to `<name>`,
    /// which is not a parameter of `<Definition>`"``, labelled at the
    /// argument's value.
    ///
    /// Severity: Error.
    SubArgumentNamesNoParameter,
    /// Origin: the second output, `reify-eval-source`
    /// (docs/prds/solve-on-the-core.md leaf ψ₂; the path argument is leaf
    /// ψ₃, #12085).
    ///
    /// Emitted for an assignment in a sub's braces, or in a keyed entry's,
    /// whose name is a path of two or more names (`sub m : Mid { leaf.t =
    /// auto }`). No argument is listed for it, neither the path nor any hop
    /// of it.
    ///
    /// Canonical message: ``"`<path>` in the braces of `<sub>`: an argument
    /// written by path is not built yet (#12085)"``, labelled at the path.
    ///
    /// Severity: Error.
    PathArgumentNotBuilt,
    /// Origin: `reify_ast::ParseErrorKind::Syntax` (task #8742). A parse error the
    /// lowering reported with no more specific kind.
    ParseSyntaxError,
    /// Origin: `reify_ast::ParseErrorKind::MemberContinuationAmbiguity` (task #8742). A
    /// member-list line the grammar joined onto the previous member's expression.
    MemberContinuationAmbiguity,
    /// Origin: `reify_ast::ParseErrorKind::UnattributedFault` (task #8742). A CST fault no
    /// lowering error touched, reported by the module-level backstop.
    UnattributedParseFault,
    /// Origin: `reify_meshing::MeshError::BudgetExceeded`, answered by
    /// `reify_kernel_gmsh::run_mesh_topological`'s element-budget check
    /// (docs/prds/fea-on-the-core.md P18; PRD prose `E_MESH_BUDGET_EXCEEDED`).
    ///
    /// Emitted when a mesh request's estimated tetrahedron count, taken from
    /// the generated surface mesh before the volume is generated, exceeds the
    /// host's element budget. The request is refused at once, with no
    /// regeneration. The stored failure that carries this code is made by the
    /// gmsh-pool leaf (#12320).
    ///
    /// Canonical message: ``"the mesh would hold an estimated <estimated>
    /// tetrahedra, over the budget of <budget>"``.
    ///
    /// Severity: Error.
    MeshBudgetExceeded,
    /// Origin: a user-function call whose callee (module, name and parameter
    /// types) is not in the evaluated function table, pushed as
    /// `UndefCause::OpContractFailed` by `reify_expr::making::function_not_called`
    /// under the old engine's reader (PRD cross-module-lexical-scoping C-I8);
    /// also the compile Error of a trait-instance call whose callee module the
    /// compiler cannot name (`reify-compiler/src/expr.rs`, instance-call arm).
    UnboundCallee,
}

impl DiagnosticCode {
    /// The E_*/W_* mnemonic bridge: the ONE table mapping the PRD-prose
    /// mnemonics to typed codes (spec-conformance ι, #6907).
    ///
    /// Rows are grouped per code, primary spelling first. A code may carry
    /// several rows (a severity-dependent spelling such as `ShellTooThick`'s
    /// `E_SHELL_TOO_THICK` / `W_SHELL_TOO_THICK`), but a mnemonic names exactly
    /// one code. Codes whose doc names no mnemonic have no row.
    ///
    /// The rows are seeded from each variant's doc comment, not derived from
    /// its name (`Shadowing` is `W_SHADOW`). `tests/diagnostic_mnemonic_bridge.rs`
    /// reconciles the two: a row whose mnemonic its variant's doc does not name,
    /// or a doc mnemonic with no row, reds it. A new variant whose doc names a
    /// mnemonic therefore adds its row here.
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
        (DiagnosticCode::MeshBudgetExceeded, "E_MESH_BUDGET_EXCEEDED"),
    ];

    /// This code's primary mnemonic (its first [`Self::MNEMONICS`] row), or
    /// `None` when its doc names none. Reads the one bridge table, so it can
    /// never disagree with [`Self::from_mnemonic`].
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
    /// `AutoTypeParamNoCandidate`'s v0.2 cross-product `0 =>` arm — see that
    /// code's doc-comment for the multi-param prefix-illustration shape. The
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
                let wire = serde_json::to_value(code)
                    .unwrap_or_else(|e| panic!("{code:?}: serialize failed: {e}"));
                assert_eq!(
                    wire,
                    serde_json::Value::String(format!("{code:?}")),
                    "{code:?}: the wire form must be the variant identifier"
                );
                let name = wire.as_str().unwrap_or_default().to_owned();
                let back = serde_json::from_value::<DiagnosticCode>(wire)
                    .unwrap_or_else(|e| panic!("{code:?}: deserialize failed: {e}"));
                assert_eq!(
                    back, code,
                    "{code:?}: the wire form must deserialize to the same code"
                );
                assert!(
                    wire_names.insert(name),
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
/// It lives in reify-types (not reify-mcp) so that the engine layer can produce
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
