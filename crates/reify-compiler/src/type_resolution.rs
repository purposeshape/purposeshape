use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, LazyLock};

use reify_core::{
    ContentHash, Diagnostic, DiagnosticCode, DiagnosticLabel, DimensionVector, SourceSpan, Type,
};
use reify_ir::{CompiledExpr, CompiledExprKind, Value};

use crate::parameterized_builtins::{
    SlotKind, SlotValue, is_parameterized_builtin_name, parameterized_builtin,
};
use crate::trait_bounds::satisfies_trait_bound;
use crate::type_arg_bounds::{BuiltinBinding, TypeArgBoundRegistries, type_arg_bound_violations};
use crate::type_args::{
    Sigma, TypeArity, TypeCtor, TypeCtorKind, bind_type_args, check_type_arity,
    substitute_type_params,
};
use crate::type_ctor_table::{CtorTypeParams, TypeCtorTable};
use crate::types::{
    CompiledTrait, CompiledTypeAlias, DefaultKind, RequirementKind, TopologyTemplate,
};
use crate::units::{
    UnitEntry, UnitRegistry, resolve_unit_expr, unit_resolve_error_to_diagnostic, unit_to_scalar,
};

/// A module's enum table: every enum it can resolve, plus the names among them it may
/// not SPELL (resolution-unification D-5: a direct import's non-pub enums, which the
/// module knows the type of but cannot name).
///
/// Name-directed lookups go through [`Self::nameable`], which skips the hidden names;
/// type-directed ones (a `match` on a value of that type) read the whole table through
/// [`Self::all_including_hidden`]. There is no `Deref` to a slice, so every read names
/// which of the two it means. The hide set travels with the table it filters, so every
/// reader that receives the table also receives the hide set; an imported trait's default
/// code compiles against a [`Self::revealing`] copy (esc-5525-9).
#[derive(Debug, Clone, Default)]
pub(crate) struct EnumTable<'a> {
    defs: EnumDefs<'a>,
    hidden: HashSet<String>,
}

/// An [`EnumTable`]'s enums: owned by a module's compile, or borrowed from the
/// caller of a seam that compiles one expression after it, so that seam copies
/// nothing. Cloning either is cheap, so a [`EnumTable::revealing`] copy shares
/// them.
#[derive(Debug, Clone)]
enum EnumDefs<'a> {
    Owned(Arc<[reify_ir::EnumDef]>),
    Borrowed(&'a [reify_ir::EnumDef]),
}

impl Default for EnumDefs<'_> {
    fn default() -> Self {
        EnumDefs::Borrowed(&[])
    }
}

impl EnumTable<'static> {
    /// `defs`, of which the `hidden` names may not be spelled.
    pub(crate) fn new(defs: Vec<reify_ir::EnumDef>, hidden: HashSet<String>) -> Self {
        EnumTable {
            defs: EnumDefs::Owned(defs.into()),
            hidden,
        }
    }

    /// `defs`, every one of them nameable.
    pub(crate) fn all_nameable(defs: Vec<reify_ir::EnumDef>) -> Self {
        Self::new(defs, HashSet::new())
    }
}

impl<'a> EnumTable<'a> {
    /// `defs`, every one of them nameable, borrowed rather than copied.
    pub(crate) fn all_nameable_borrowed(defs: &'a [reify_ir::EnumDef]) -> Self {
        EnumTable {
            defs: EnumDefs::Borrowed(defs),
            hidden: HashSet::new(),
        }
    }

    /// The enums the module may spell by name: every one but the hidden ones. Every
    /// name-directed enum lookup goes through here.
    pub(crate) fn nameable(&self) -> impl Iterator<Item = &reify_ir::EnumDef> {
        self.all_including_hidden()
            .iter()
            .filter(|e| !self.hidden.contains(&e.name))
    }

    /// Every enum in the table, the hidden ones included: for a TYPE-directed read,
    /// which looks up the enum a value already has. A lookup of a name the source
    /// SPELLS goes through [`Self::nameable`] instead.
    pub(crate) fn all_including_hidden(&self) -> &[reify_ir::EnumDef] {
        match &self.defs {
            EnumDefs::Owned(defs) => defs,
            EnumDefs::Borrowed(defs) => defs,
        }
    }

    /// The same table with `names` no longer hidden. A new value: `self` is unchanged.
    pub(crate) fn revealing(&self, names: &HashSet<String>) -> EnumTable<'a> {
        EnumTable {
            defs: self.defs.clone(),
            hidden: self.hidden.difference(names).cloned().collect(),
        }
    }
}

/// The enums a bare type name falls back to when it names no builtin, alias,
/// structure or trait (task 2998): each [`EnumTable::nameable`] enum's name,
/// mapped to its declared type params so a bare GENERIC name is held to
/// R2(b)/R3 by [`resolve_argless_enum_annotation`].
#[derive(Debug, Clone, Default)]
pub(crate) struct EnumFallback(HashMap<String, Vec<reify_ir::TypeParam>>);

impl EnumFallback {
    /// The fallback over `table`'s nameable enums; a later same-named enum
    /// wins.
    pub(crate) fn of(table: &EnumTable<'_>) -> Self {
        EnumFallback(
            table
                .nameable()
                .map(|e| (e.name.clone(), e.type_params.clone()))
                .collect(),
        )
    }
}

/// The user enums (local or imported) that SHADOW a same-named lower-tier
/// `structure def` in declared-type positions, and which of them are generic
/// (task #5429; PRD `docs/prds/v0_6/uniform-member-access.md` §4 M5 / D8). The
/// membership rule is [`crate::name_env::enums_shadowing_templates`].
///
/// Motivating defect: `std.tolerancing` (default prelude) declares
/// `structure def Fit`, so a user module that declares its own `enum Fit` and a
/// `param fit : Fit` had that param lowered to `Type::StructureRef("Fit")`.
///
/// How this differs from the [`EnumFallback`]:
/// - **Membership.** Only user enums that outrank every same-named template's
///   tier, whereas the fallback holds every nameable enum, prelude included. A
///   STD enum must never shadow a user structure.
/// - **Precedence.** The shadow OVERRIDES the structure-name arm's result; the
///   fallback is a LAST RESORT consulted only after that arm has failed.
///
/// A module's compile has ONE shadow, on its `CompilationCtx`, and every phase
/// resolves with it: every phase that lowers a declared type name must agree on
/// what a shadowed name means, or trait conformance and overload resolution
/// reject the mismatched pair (esc-5429-1).
///
/// The generic members are read only by [`provisional_type_params`]: a
/// type-parameter default naming one keeps the `StructureRef` fallback, because
/// a bare `Type::Enum` would fill none of the enum's defaults and check no
/// arity, so a declaration whose direct spelling is rejected would pass
/// silently (#6399). The full lowering, [`lower_type_params`], applies the
/// bare-generic-enum arity rule to such a default instead (#5994).
#[derive(Debug, Clone, Default)]
pub(crate) struct EnumShadow {
    names: HashSet<String>,
    generic: HashSet<String>,
}

impl EnumShadow {
    /// The shadow of `names`, of which the `generic` names are generic enums.
    pub(crate) fn new(names: HashSet<String>, generic: HashSet<String>) -> Self {
        EnumShadow { names, generic }
    }
}

/// The names a type expression resolves against: the module's aliases,
/// structures and traits, and the type and dimension-kinded parameters in
/// scope (#8643).
///
/// Every resolver takes one by reference. A narrower or wider scope is a
/// context DERIVED by value ([`Self::with_type_params`], [`Self::with_aliases`]),
/// so deriving never changes the context derived from: a callee cannot leak a
/// scope back to its caller, and nothing needs restoring afterwards.
#[derive(Clone, Copy)]
pub(crate) struct ResolutionCtx<'a> {
    aliases: &'a TypeAliasRegistry,
    /// The structures and enums in scope, with their declared type parameters.
    ctors: &'a TypeCtorTable,
    traits: &'a HashSet<String>,
    type_params: &'a HashSet<String>,
    dim_params: &'a HashSet<String>,
    /// The enums a bare name falls back to; `None` means not installed:
    /// see [`Self::with_enum_fallback`].
    enum_fallback: Option<&'a EnumFallback>,
    /// The user enums that shadow a same-named structure.
    shadow: &'a EnumShadow,
    /// The alias entries whose bodies are being resolved, innermost first:
    /// see [`Self::alias_frame`].
    alias_stack: Option<&'a AliasFrame<'a>>,
    /// How a local constructor's written defaults are read when it is padded:
    /// see [`Self::lowering_written_defaults`].
    written_defaults: WrittenDefaults,
}

/// How [`ctor_type_params`] reads a local constructor's written defaults.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WrittenDefaults {
    /// Through the full resolver (PRD D2), falling back to the lowering.
    Resolve,
    /// By [`provisional_type_params`]'s lowering only: a constructor padded while
    /// one of its own defaults is being resolved, so a self-referential
    /// default (`structure def A<T, U = A<T>>`) terminates.
    Lower,
}

/// One alias entry on a [`ResolutionCtx`]'s alias stack: the deferred arm of
/// [`resolve_type_expr`] is resolving this entry's body, and `parent` is the
/// stack it was entered from.
///
/// The stack is a list of frames on the Rust call stack, linked by shared
/// borrows: entering an entry derives a child context and never changes the
/// one entered from, so leaving it needs no cleanup.
pub(crate) struct AliasFrame<'a> {
    entry: AliasEntryId,
    parent: Option<&'a AliasFrame<'a>>,
}

static NO_NAMES: LazyLock<HashSet<String>> = LazyLock::new(HashSet::new);
static NO_ALIASES: LazyLock<TypeAliasRegistry> = LazyLock::new(TypeAliasRegistry::new);
static NO_CTORS: LazyLock<TypeCtorTable> = LazyLock::new(TypeCtorTable::default);
static NO_SHADOW: LazyLock<EnumShadow> = LazyLock::new(EnumShadow::default);

impl<'a> ResolutionCtx<'a> {
    /// Builtins only: no alias, structure, trait or parameter is in scope, and
    /// no enum shadows a name.
    pub(crate) fn empty() -> ResolutionCtx<'static> {
        ResolutionCtx {
            aliases: &NO_ALIASES,
            ctors: &NO_CTORS,
            traits: &NO_NAMES,
            type_params: &NO_NAMES,
            dim_params: &NO_NAMES,
            enum_fallback: None,
            shadow: &NO_SHADOW,
            alias_stack: None,
            written_defaults: WrittenDefaults::Resolve,
        }
    }

    /// A module's declared names and its enum shadow, with no parameter in
    /// scope.
    pub(crate) fn module(
        aliases: &'a TypeAliasRegistry,
        ctors: &'a TypeCtorTable,
        traits: &'a HashSet<String>,
        shadow: &'a EnumShadow,
    ) -> Self {
        ResolutionCtx {
            aliases,
            ctors,
            traits,
            type_params: &NO_NAMES,
            dim_params: &NO_NAMES,
            enum_fallback: None,
            shadow,
            alias_stack: None,
            written_defaults: WrittenDefaults::Resolve,
        }
    }

    /// This context with `type_params` in scope, of which the `dim_params` are
    /// dimension-kinded (`Q: Dimension`): such a name resolves in a dimension
    /// slot (`Scalar<Q>`) and is a kind error as a bare type.
    pub(crate) fn with_type_params<'b>(
        &self,
        type_params: &'b HashSet<String>,
        dim_params: &'b HashSet<String>,
    ) -> ResolutionCtx<'b>
    where
        'a: 'b,
    {
        ResolutionCtx {
            type_params,
            dim_params,
            ..*self
        }
    }

    /// This context with `type_params` in scope, none of them dimension-kinded.
    pub(crate) fn with_plain_type_params<'b>(
        &self,
        type_params: &'b HashSet<String>,
    ) -> ResolutionCtx<'b>
    where
        'a: 'b,
    {
        self.with_type_params(type_params, &NO_NAMES)
    }

    /// This context with its alias names resolved in `aliases` instead.
    pub(crate) fn with_aliases<'b>(&self, aliases: &'b TypeAliasRegistry) -> ResolutionCtx<'b>
    where
        'a: 'b,
    {
        ResolutionCtx { aliases, ..*self }
    }

    /// This context with `fallback` as its enum fallback, replacing any it had.
    ///
    /// The fallback is present only inside some dynamic extents: a site derives
    /// it at an extent's entry and passes the derived context to everything that
    /// runs in that extent (the rule is PRD
    /// `docs/prds/v0_6/compiler-module-namespace.md` D7). The sites are what
    /// `git grep -n with_enum_fallback -- crates/reify-compiler/src` finds: that
    /// search is the authority, and no list of them is kept. Whether the
    /// fallback should be present everywhere is undecided.
    pub(crate) fn with_enum_fallback<'b>(&self, fallback: &'b EnumFallback) -> ResolutionCtx<'b>
    where
        'a: 'b,
    {
        ResolutionCtx {
            enum_fallback: Some(fallback),
            ..*self
        }
    }

    /// This context with `shadow` as its enum shadow, replacing any it had.
    pub(crate) fn with_enum_shadow<'b>(&self, shadow: &'b EnumShadow) -> ResolutionCtx<'b>
    where
        'a: 'b,
    {
        ResolutionCtx { shadow, ..*self }
    }

    /// Whether a user enum (local or imported) shadows `name` here. The
    /// resolver override and conformance's shadowed-obligation check both ask
    /// through here, so both see the same set.
    pub(crate) fn is_shadowing_enum_name(&self, name: &str) -> bool {
        self.shadow.names.contains(name)
    }

    /// A frame for resolving `entry`'s body under this context, or `None` when
    /// `entry` is already on the alias stack, i.e. its body reaches itself: a
    /// cycle, which the caller must not recurse into. Enter the frame with
    /// [`Self::entering`].
    ///
    /// Identity is the ENTRY ([`AliasEntryId`]), not the alias name: one name
    /// can denote different entries in an importer's registry and in a
    /// `body_scope` registry, and a name key reports a false cycle when a body
    /// reaches the defining module's own same-named alias (#10354).
    pub(crate) fn alias_frame(&self, entry: &'a TypeAliasEntry) -> Option<AliasFrame<'a>> {
        let entry = entry.identity();
        let mut frame = self.alias_stack;
        while let Some(f) = frame {
            if f.entry == entry {
                return None;
            }
            frame = f.parent;
        }
        Some(AliasFrame {
            entry,
            parent: self.alias_stack,
        })
    }

    /// This context with `frame` pushed onto its alias stack.
    pub(crate) fn entering<'b>(&self, frame: &'b AliasFrame<'b>) -> ResolutionCtx<'b>
    where
        'a: 'b,
    {
        ResolutionCtx {
            alias_stack: Some(frame),
            ..*self
        }
    }

    /// This context, reading every written default it pads a constructor with
    /// by the lowering alone. A written default is resolved under this, so a
    /// constructor named inside a default never resolves its own defaults
    /// again: that recursion cannot run away.
    fn lowering_written_defaults(&self) -> Self {
        ResolutionCtx {
            written_defaults: WrittenDefaults::Lower,
            ..*self
        }
    }

    /// This context with no parameter in scope.
    fn without_params(&self) -> Self {
        self.with_type_params(&NO_NAMES, &NO_NAMES)
    }

    /// This context with its type parameters kept and none of them
    /// dimension-kinded.
    fn without_dim_params(&self) -> Self {
        self.with_type_params(self.type_params, &NO_NAMES)
    }

    pub(crate) fn aliases(&self) -> &'a TypeAliasRegistry {
        self.aliases
    }

    /// The structure names in scope.
    pub(crate) fn structures(&self) -> &'a HashSet<String> {
        self.ctors.structure_names()
    }

    /// The structures and enums in scope, with their declared type parameters.
    pub(crate) fn ctors(&self) -> &'a TypeCtorTable {
        self.ctors
    }

    /// Whether `name` is a structure in scope.
    pub(crate) fn is_structure(&self, name: &str) -> bool {
        self.ctors.is_structure(name)
    }
}

/// The fallback enum named `name` (see [`ResolutionCtx::with_enum_fallback`])
/// resolved as an argument-less annotation, or `None` when `rctx` has no
/// fallback or no enum of that name.
fn resolve_fallback_bare_enum(
    name: &str,
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) -> Option<Type> {
    let type_params = rctx.enum_fallback?.0.get(name)?;
    Some(resolve_argless_enum_annotation(
        name,
        type_params,
        diagnostics,
        span,
    ))
}

/// A constructor's declared type parameters, with each default resolved for
/// a use site under `rctx` (PRD
/// docs/prds/v0_6/generic-instantiation-and-call-binding.md §5 D2).
///
/// A prelude constructor's compiled parameters are borrowed. A local one starts
/// from [`provisional_type_params`]'s lowering (bounds and the fallback defaults);
/// each written default is then resolved through the full resolver, with the
/// earlier sibling parameters in scope, each kinded as written (see
/// [`resolve_written_defaults`]), and replaces the lowering when it resolves.
/// An unresolved default keeps the lowering (an unknown name stays a
/// `StructureRef`). The diagnostics raised here are
/// discarded: declaration-site default validation is the type_param_defaults
/// phase's (#5994), which reports a malformed default once, at the default.
fn ctor_type_params<'p>(
    params: &'p CtorTypeParams,
    rctx: &ResolutionCtx,
) -> Cow<'p, [reify_ir::TypeParam]> {
    let decls = match params {
        CtorTypeParams::Compiled(compiled) => return Cow::Borrowed(compiled),
        CtorTypeParams::Written(decls) => decls,
    };
    let mut lowered = provisional_type_params(decls, rctx);
    if rctx.written_defaults == WrittenDefaults::Lower {
        return Cow::Owned(lowered);
    }
    for written in resolve_written_defaults(decls, rctx) {
        if let Some(resolved) = written.resolved {
            lowered[written.index].default = Some(resolved);
        }
    }
    Cow::Owned(lowered)
}

/// The full lowering of a written type-parameter list: each default resolves
/// as the same type written in an annotation would under `rctx`, with only the
/// earlier sibling parameters in scope, and a default that names nothing is one
/// coded `UnresolvedType` error at the default, lowered to `Type::Error`.
/// [`provisional_type_params`] is the other lowering, used where the module's
/// entity names are not bound yet.
pub(crate) fn lower_type_params(
    decls: &[reify_ast::TypeParamDecl],
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<reify_ir::TypeParam> {
    let mut lowered: Vec<reify_ir::TypeParam> = decls
        .iter()
        .map(|decl| reify_ir::TypeParam {
            name: decl.name.clone(),
            bounds: trait_bounds_of(decl),
            default: None,
        })
        .collect();
    for mut written in resolve_written_defaults(decls, rctx) {
        let decl = &decls[written.index];
        let Some(default) = decl.default.as_ref() else {
            continue;
        };
        // A qualified associated-type default is not resolved here: it lowers
        // to `None`, with no diagnostic.
        if matches!(default.kind, reify_ast::TypeExprKind::QualifiedAssoc { .. }) {
            continue;
        }
        let reported = written
            .diagnostics
            .iter()
            .any(|d| d.severity == reify_core::Severity::Error);
        diagnostics.append(&mut written.diagnostics);
        lowered[written.index].default = Some(written.resolved.unwrap_or_else(|| {
            if !reported {
                diagnostics.push(
                    Diagnostic::error(format!(
                        "unresolved type in the default of type parameter '{}': {default}",
                        decl.name
                    ))
                    .with_code(DiagnosticCode::UnresolvedType)
                    .with_label(DiagnosticLabel::new(default.span, "unknown type")),
                );
            }
            Type::Error
        }));
    }
    lowered
}

/// One written default resolved by [`resolve_written_defaults`].
struct WrittenDefault {
    /// The parameter's position in its list.
    index: usize,
    /// The resolver's result; `None` when the default did not resolve.
    resolved: Option<Type>,
    /// What the resolver reported while resolving it.
    diagnostics: Vec<Diagnostic>,
}

/// Each written default of `decls` resolved through the full resolver under
/// `rctx`'s names, with only the parameters declared EARLIER in scope, each
/// kinded as written (a `Dimension`-bounded sibling is dimension-kinded, as a
/// fn signature kinds it). Constructors named inside a default are
/// padded by the lowering only, so a self-referential default terminates.
fn resolve_written_defaults(
    decls: &[reify_ast::TypeParamDecl],
    rctx: &ResolutionCtx,
) -> Vec<WrittenDefault> {
    // A list with no written default has nothing to resolve (the common case),
    // and a parameter after the last default is never in scope for one, so the
    // loop stops there and a defaultless list builds no set.
    let Some(last_defaulted) = decls.iter().rposition(|decl| decl.default.is_some()) else {
        return Vec::new();
    };
    let base = rctx.without_params().lowering_written_defaults();
    // The parameters declared before the one being resolved, grown as the loop
    // advances. A parameter joins only AFTER its own default is resolved, so a
    // default never sees its own parameter or a later sibling.
    let mut earlier: HashSet<String> = HashSet::with_capacity(last_defaulted);
    // The dimension-kinded subset of `earlier`.
    let mut earlier_dim: HashSet<String> = HashSet::new();
    let mut written = Vec::new();
    for (index, decl) in decls[..=last_defaulted].iter().enumerate() {
        if let Some(default) = decl.default.as_ref() {
            let mut diagnostics = Vec::new();
            let resolved = resolve_type_expr(
                default,
                &base.with_type_params(&earlier, &earlier_dim),
                &mut diagnostics,
            );
            written.push(WrittenDefault {
                index,
                resolved,
                diagnostics,
            });
        }
        if is_dimension_kinded(decl) {
            earlier_dim.insert(decl.name.clone());
        }
        earlier.insert(decl.name.clone());
    }
    written
}

/// Whether a written type parameter is dimension-kinded: declared with a
/// `Dimension` bound (`Q: Dimension`).
pub(crate) fn is_dimension_kinded(decl: &reify_ast::TypeParamDecl) -> bool {
    decl.bounds.iter().any(|b| b == "Dimension")
}

/// A registry entry's identity for the alias cycle checks: its address.
///
/// Since #10297/#10354 an alias is identified by its scope and its name, and
/// the entry's address is exactly that pair while the entry is borrowed: an
/// [`AliasFrame`] cannot outlive the borrow of the entry it was made for, and
/// the hop walk's `visited` set lives inside one borrow of its registry. The
/// address is never dereferenced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct AliasEntryId(*const TypeAliasEntry);

/// Whether an alias's body is read where the alias is USED: a parametric alias
/// is instantiated at each use site, and a non-parametric one the alias DFS
/// left unresolved (typically because its body names an entity, task 6259)
/// is finished there by the deferred arm of
/// [`resolve_type_expr`]. Exactly these
/// aliases carry their body, and the scope its alias names bind in, across a
/// module boundary.
fn body_read_at_use_site(
    type_params: &[reify_ir::TypeParam],
    resolved_type: Option<&Type>,
) -> bool {
    !type_params.is_empty() || resolved_type.is_none()
}

/// Internal type alias entry — stored in the registry during compilation.
///
/// For non-parameterized aliases, `resolved_type` holds the fully-resolved `Type`.
/// For parameterized aliases, `type_params` is non-empty and `type_expr` holds the
/// original `TypeExpr` for deferred substitution at each use site.
#[derive(Debug, Clone)]
pub(crate) struct TypeAliasEntry {
    pub(crate) name: String,
    /// The resolved type for non-parameterized aliases; `None` for parameterized aliases
    /// (which require instantiation with concrete type arguments).
    pub(crate) resolved_type: Option<Type>,
    /// Type parameters for parameterized aliases (empty for simple aliases).
    pub(crate) type_params: Vec<reify_ir::TypeParam>,
    /// The original type expression, stored for parameterized alias substitution.
    pub(crate) type_expr: Option<reify_ast::TypeExpr>,
    /// The defining module's alias bindings for `type_expr`, captured when the
    /// alias was exported (task 10297). See [`Self::body_registry`].
    pub(crate) body_scope: Option<Arc<TypeAliasRegistry>>,
    pub(crate) is_pub: bool,
    pub(crate) span: SourceSpan,
    pub(crate) content_hash: ContentHash,
}

impl TypeAliasEntry {
    /// The registry this entry's body resolves its ALIAS names against: the
    /// defining module's captured scope when the entry carries one, otherwise
    /// `found_in`, the registry the entry was looked up in.
    ///
    /// This is what keeps an importer's own alias from capturing a name in an
    /// imported body, parametric (task 10297) or entity-bodied (task 10354).
    /// Entity names in the body still resolve at the use site; a parametric
    /// body reaches them through the use site's [`ResolutionCtx`].
    pub(crate) fn body_registry<'a>(
        &'a self,
        found_in: &'a TypeAliasRegistry,
    ) -> &'a TypeAliasRegistry {
        self.body_scope.as_deref().unwrap_or(found_in)
    }

    /// This entry's identity for the alias cycle checks.
    fn identity(&self) -> AliasEntryId {
        AliasEntryId(std::ptr::from_ref(self))
    }

    /// Convert to the public `CompiledTypeAlias` representation, carrying the `type_expr`
    /// body across the module boundary for parameterized alias instantiation,
    /// together with the scope the entry was itself imported with, if any.
    pub(crate) fn into_compiled(self) -> CompiledTypeAlias {
        let body_scope = self
            .body_scope
            .as_deref()
            .map(TypeAliasRegistry::scope_members);
        CompiledTypeAlias {
            name: self.name,
            resolved_type: self.resolved_type,
            type_params: self.type_params,
            type_expr: self.type_expr,
            body_scope,
            is_pub: self.is_pub,
            span: self.span,
            content_hash: self.content_hash,
        }
    }

    /// Construct a `TypeAliasEntry` from a prelude `CompiledTypeAlias`.
    ///
    /// `type_expr` is cloned from the `CompiledTypeAlias` body so that parametric
    /// prelude aliases (e.g. `Rate<Q: Dimension> = Q / Time`) carry their body
    /// across the module boundary.  This enables `resolve_parameterized_alias` to
    /// instantiate them at use sites via `resolve_type_alias_expr_with_subst`.
    ///
    /// An UNRESOLVED non-parametric alias (`resolved_type: None`) also carries
    /// its body across (task 6259). Such an entry is an alias whose body names
    /// an entity — `pub type Fq = SomeEnum` / `= SomeStructureDef` /
    /// `= SomeOccurrenceDef` / `= SomeTrait`; the alias DFS runs before those
    /// name sets exist, so it legitimately leaves the entry unresolved, and the
    /// deferred use-site arm in `resolve_type_expr` reads
    /// `type_expr` to finish the job. Dropping the body here would leave the
    /// seeded entry with BOTH `resolved_type: None` and `type_expr: None`, so
    /// that arm could not fire and the use site would report a hard
    /// `unresolved type` for the rest of the module.
    ///
    /// The allocation optimisation is retained for the overwhelmingly common
    /// case: an already-resolved non-parametric alias still skips the deep
    /// clone, because it resolves via `resolved_type` and no path reads its
    /// body. Only the parametric and the still-unresolved entries pay for it.
    pub(crate) fn from_compiled_for_prelude(cta: &CompiledTypeAlias) -> TypeAliasEntry {
        TypeAliasEntry {
            name: cta.name.clone(),
            resolved_type: cta.resolved_type.clone(),
            type_params: cta.type_params.clone(),
            type_expr: if body_read_at_use_site(&cta.type_params, cta.resolved_type.as_ref()) {
                cta.type_expr.clone()
            } else {
                None
            },
            body_scope: cta
                .body_scope
                .as_deref()
                .map(|scope| Arc::new(TypeAliasRegistry::from_scope(scope))),
            is_pub: cta.is_pub,
            span: cta.span,
            content_hash: cta.content_hash,
        }
    }
}

/// Registry mapping type alias names to compiled alias entries.
/// Built during the pre-pass so type resolution can check aliases.
/// Entries iterate in ascending name order, so `CompiledModule.type_aliases`
/// and the `iter()`-driven diagnostics are deterministic across builds.
#[derive(Debug, Clone)]
pub(crate) struct TypeAliasRegistry {
    entries: BTreeMap<String, TypeAliasEntry>,
    /// Names of entries seeded from prelude modules (not user-declared).
    ///
    /// `into_compiled()` and `iter()` exclude these so the user module's
    /// exported `type_aliases` and content hash only reflect its own declarations,
    /// mirroring the units pattern (`ctx.compiled_units` only contains user-declared
    /// units, not prelude-seeded ones).
    seeded_names: HashSet<String>,
}

impl TypeAliasRegistry {
    /// Create an empty registry.
    pub(crate) fn new() -> Self {
        TypeAliasRegistry {
            entries: BTreeMap::new(),
            seeded_names: HashSet::new(),
        }
    }

    /// Register a type alias entry. Returns `Err(entry)` if the name is already registered.
    pub(crate) fn register(&mut self, entry: TypeAliasEntry) -> Result<(), Box<TypeAliasEntry>> {
        if self.entries.contains_key(&entry.name) {
            Err(Box::new(entry))
        } else {
            self.entries.insert(entry.name.clone(), entry);
            Ok(())
        }
    }

    /// Register an alias entry seeded from a prelude module (not user-declared).
    ///
    /// Like `register`, but marks the entry as prelude-seeded so `into_compiled()`
    /// and `iter()` exclude it from the user module's exported alias set and
    /// content hash.  This mirrors the units pattern: prelude-seeded entries are
    /// available for type resolution (via `lookup`) but are NOT re-exported through
    /// the user module's `type_aliases` field.
    ///
    /// Returns `Err(entry)` if the name is already registered (collision).
    pub(crate) fn register_as_prelude_seed(
        &mut self,
        entry: TypeAliasEntry,
    ) -> Result<(), Box<TypeAliasEntry>> {
        if self.entries.contains_key(&entry.name) {
            Err(Box::new(entry))
        } else {
            self.seeded_names.insert(entry.name.clone());
            self.entries.insert(entry.name.clone(), entry);
            Ok(())
        }
    }

    /// Look up a type alias by name.
    pub(crate) fn lookup(&self, name: &str) -> Option<&TypeAliasEntry> {
        self.entries.get(name)
    }

    /// Look up a type alias this module declares itself, excluding the
    /// prelude-seeded entries.
    pub(crate) fn lookup_declared(&self, name: &str) -> Option<&TypeAliasEntry> {
        self.entries
            .get(name)
            .filter(|e| !self.seeded_names.contains(&e.name))
    }

    /// Replace the type-parameter head of the alias this module declares as
    /// `name` at `span`. A prelude seed, and a duplicate declaration (whose
    /// span is not the registered entry's), are left untouched.
    pub(crate) fn set_declared_type_params(
        &mut self,
        name: &str,
        span: SourceSpan,
        type_params: Vec<reify_ir::TypeParam>,
    ) {
        if self.seeded_names.contains(name) {
            return;
        }
        if let Some(entry) = self.entries.get_mut(name).filter(|e| e.span == span) {
            entry.type_params = type_params;
        }
    }

    /// Iterate over user-declared alias entries (excluding prelude-seeded entries),
    /// in ascending name order.
    ///
    /// Used by `compute_module_hash` to ensure only user-declared aliases influence
    /// the module's content hash — changes to prelude aliases must not invalidate
    /// the content hash of user modules that don't declare or redeclare them.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &TypeAliasEntry> {
        self.entries
            .values()
            .filter(|e| !self.seeded_names.contains(&e.name))
    }

    /// Consume the registry, returning compiled entries for user-declared aliases only,
    /// in ascending name order.
    ///
    /// Excludes prelude-seeded entries (registered via `register_as_prelude_seed`) so
    /// the user module's exported `type_aliases` only contains its own declarations —
    /// prelude aliases are visible for resolution but are not re-exported.
    ///
    /// Every alias whose body is read at a use site ([`body_read_at_use_site`])
    /// is exported with its [`Self::defining_scope`], so an importer resolves
    /// its body's alias names against this module's bindings.
    pub(crate) fn into_compiled(self) -> Vec<CompiledTypeAlias> {
        let mut scopes: HashMap<String, Vec<CompiledTypeAlias>> = self
            .iter()
            .filter(|e| body_read_at_use_site(&e.type_params, e.resolved_type.as_ref()))
            .map(|e| (e.name.clone(), self.defining_scope(e)))
            .collect();
        self.entries
            .into_iter()
            .filter(|(name, _)| !self.seeded_names.contains(name))
            .map(|(name, e)| CompiledTypeAlias {
                body_scope: scopes.remove(&name),
                ..e.into_compiled()
            })
            .collect()
    }

    /// The alias bindings `entry`'s body names, transitively, as this module
    /// sees them: its own declarations and the aliases seeded into it, keyed by
    /// name. A name with no binding here is an entity or builtin name, which
    /// resolves at the use site. A member keeps the scope it was itself
    /// imported with; one without a scope resolves inside this one, so the
    /// walk follows a member's body only when that body will be read here (an
    /// unresolved member that carries no scope of its own). The visited map
    /// ends the walk on an alias cycle.
    ///
    /// Members are deliberately not filtered on `is_pub`. The scope is what
    /// the body means here, and a body can reach a private alias through a
    /// member the walk follows. Rejecting a pub parametric alias that names a
    /// non-pub one (`validate_pub_parametric_alias_def_site` case (c)) is a
    /// visibility policy on its direct body names, not what makes this scope
    /// resolve.
    fn defining_scope(&self, entry: &TypeAliasEntry) -> Vec<CompiledTypeAlias> {
        let mut members: BTreeMap<&str, &TypeAliasEntry> = BTreeMap::new();
        let mut pending = vec![entry];
        while let Some(owner) = pending.pop() {
            let Some(body) = owner.type_expr.as_ref() else {
                continue;
            };
            for name in collect_type_expr_names(body) {
                if owner.type_params.iter().any(|tp| tp.name == name) {
                    continue;
                }
                let Some((key, member)) = self.entries.get_key_value(&name) else {
                    continue;
                };
                if members.insert(key, member).is_none()
                    && member.resolved_type.is_none()
                    && member.body_scope.is_none()
                {
                    pending.push(member);
                }
            }
        }
        members
            .into_values()
            .cloned()
            .map(TypeAliasEntry::into_compiled)
            .collect()
    }

    /// A body scope's registry: every member registered as a plain entry.
    fn from_scope(scope: &[CompiledTypeAlias]) -> TypeAliasRegistry {
        let mut registry = TypeAliasRegistry::new();
        for member in scope {
            let _ = registry.register(TypeAliasEntry::from_compiled_for_prelude(member));
        }
        registry
    }

    /// The inverse of [`Self::from_scope`].
    fn scope_members(&self) -> Vec<CompiledTypeAlias> {
        self.entries
            .values()
            .cloned()
            .map(TypeAliasEntry::into_compiled)
            .collect()
    }
}

impl Default for TypeAliasRegistry {
    fn default() -> Self {
        TypeAliasRegistry::new()
    }
}

/// Resolve a `TypeExpr` name to a `DimensionVector`.
///
/// Maps dimension type names to their corresponding `DimensionVector` constants.
/// Returns `None` and emits a diagnostic for unrecognized names.
pub(crate) fn resolve_dimension_type(
    type_expr: &reify_ast::TypeExpr,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<DimensionVector> {
    let name = match &type_expr.kind {
        reify_ast::TypeExprKind::Named { name, .. } => name.as_str(),
        reify_ast::TypeExprKind::DimensionalOp { .. } => return None,
        // A function / arrow type has no dimension.
        reify_ast::TypeExprKind::Function { .. } => return None,
        reify_ast::TypeExprKind::IntegerLiteral(_) => return None,
        // Auto type-args (e.g. `auto: Seal`) cannot be resolved to a dimension;
        // `auto:` is resolved only at sub-component call-sites (auto_type_param_phase.rs).
        reify_ast::TypeExprKind::Auto { .. } => return None,
        // Qualified assoc-type refs (e.g. `Beam::Material`) cannot be resolved to
        // a dimension here; resolution deferred to task ιₑ.
        reify_ast::TypeExprKind::QualifiedAssoc { .. } => return None,
    };
    // Scan the shared table (name → dimension direction).
    if let Some((dim, _)) = reify_core::NAMED_DIMENSIONS
        .iter()
        .find(|(_, n)| *n == name)
    {
        return Some(*dim);
    }
    // "Dimensionless" is intentionally absent from NAMED_DIMENSIONS (canonical_name returns
    // None for it), but resolve_dimension_type must still accept it.
    // "Real" is the unified dimension-position synonym for "Dimensionless" (PRD Open Q2):
    // Vector3<Real>, Scalar<Real>, Point3<Real> resolve identically to their <Dimensionless> form.
    if name == "Dimensionless" || name == "Real" {
        return Some(DimensionVector::DIMENSIONLESS);
    }
    // Unknown name: emit a diagnostic whose expected-names list is derived from the shared
    // table chained with "Dimensionless" so it cannot drift from NAMED_DIMENSIONS.
    // The list is exposed both in the prose message and in the structured `candidates` field;
    // downstream consumers (LSP quick-fixes, IDE tooling) should prefer the structured field
    // rather than parsing the prose.
    //
    // Build as Vec<&str> once so the prose join and the structured candidates share one
    // source of truth; with_candidates owns the &str→String conversion.
    let candidate_strs: Vec<&str> = reify_core::NAMED_DIMENSIONS
        .iter()
        .map(|(_, n)| *n)
        .chain(std::iter::once("Dimensionless"))
        .collect();
    let names_list = candidate_strs.join(", ");
    diagnostics.push(
        Diagnostic::error(format!(
            "unknown dimension type '{}': expected one of {}",
            name, names_list
        ))
        .with_label(DiagnosticLabel::new(
            type_expr.span,
            "unrecognized dimension type",
        ))
        .with_candidates(candidate_strs),
    );
    None
}

/// Evaluate a constant expression to a `f64` value.
///
/// Supports: `NumberLiteral`, `BinOp` on constant sub-expressions,
/// unary negation (`UnOp`), and `QuantityLiteral` (resolved via the registry
/// first, then the hardcoded fallback table).
///
/// Returns `None` and emits a diagnostic for non-constant expressions.
pub(crate) fn evaluate_const_expr(
    expr: &reify_ast::Expr,
    registry: &UnitRegistry,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<f64> {
    match &expr.kind {
        reify_ast::ExprKind::NumberLiteral { value: v, .. } => Some(*v),
        reify_ast::ExprKind::BinOp { op, left, right } => {
            let lhs = evaluate_const_expr(left, registry, diagnostics)?;
            let rhs = evaluate_const_expr(right, registry, diagnostics)?;
            let result = match op.as_str() {
                "+" => Some(lhs + rhs),
                "-" => Some(lhs - rhs),
                "*" => Some(lhs * rhs),
                "/" => {
                    if rhs == 0.0 {
                        diagnostics.push(
                            Diagnostic::error("division by zero in unit conversion expression")
                                .with_label(DiagnosticLabel::new(expr.span, "here")),
                        );
                        return None;
                    }
                    Some(lhs / rhs)
                }
                other => {
                    diagnostics.push(
                        Diagnostic::error(format!(
                            "unsupported operator '{}' in unit conversion expression",
                            other
                        ))
                        .with_label(DiagnosticLabel::new(expr.span, "here")),
                    );
                    None
                }
            };
            // Guard: reject non-finite arithmetic results (inf, NaN from overflow).
            if let Some(v) = result
                && !v.is_finite()
            {
                diagnostics.push(
                    Diagnostic::error("overflow in unit conversion expression")
                        .with_label(DiagnosticLabel::new(expr.span, "result is not finite")),
                );
                return None;
            }
            result
        }
        reify_ast::ExprKind::UnOp { op, operand } => {
            let val = evaluate_const_expr(operand, registry, diagnostics)?;
            match op.as_str() {
                "-" => Some(-val),
                other => {
                    diagnostics.push(
                        Diagnostic::error(format!(
                            "unsupported unary operator '{}' in unit conversion expression",
                            other
                        ))
                        .with_label(DiagnosticLabel::new(expr.span, "here")),
                    );
                    None
                }
            }
        }
        reify_ast::ExprKind::QuantityLiteral { value, unit } => {
            // Route compound unit expressions (Mul/Div/Pow) through resolve_unit_expr,
            // which folds the factor product and dimension vector.  The bare-unit path
            // (UnitExpr::Unit(name)) is left unchanged — it handles affine units and
            // the hardcoded fallback via the existing registry lookup + unit_to_scalar.
            //
            // Dimension is intentionally discarded from Ok((factor, _dim)).  A unit
            // conversion factor is a pure scalar; the declared dimension comes from the
            // unit's `: Dim` annotation, not from the conversion expression.
            //
            // NOTE: there is no cross-check between the folded DimensionVector and the
            // declared `: Dim` annotation.  A declaration like `unit foo : Length = 1mm^2`
            // (compound yields Area, annotation says Length) is accepted silently — the
            // folded `_dim` is simply dropped.  This matches the bare-unit path (which
            // also returns only a scalar factor).  If mismatch validation is ever desired
            // it would live here: compare `_dim` against the dimension resolved from the
            // `: Dim` annotation at the call site in `compile_unit`.
            let unit = match unit {
                reify_ast::UnitExpr::Unit(name) => name,
                compound @ (reify_ast::UnitExpr::Mul(..)
                | reify_ast::UnitExpr::Div(..)
                | reify_ast::UnitExpr::Pow(..)) => {
                    match resolve_unit_expr(compound, registry, expr.span) {
                        Ok((factor, _dim)) => {
                            let si = value * factor;
                            if !si.is_finite() {
                                diagnostics.push(
                                    Diagnostic::error("overflow in unit conversion expression")
                                        .with_label(DiagnosticLabel::new(
                                            expr.span,
                                            "result is not finite",
                                        )),
                                );
                                return None;
                            }
                            return Some(si);
                        }
                        Err(e) => {
                            diagnostics.push(unit_resolve_error_to_diagnostic(&e));
                            return None;
                        }
                    }
                }
            };
            // Try registry first, then hardcoded fallback.
            if let Some(entry) = registry.lookup(unit) {
                // Affine (offset) units cannot be used in unit conversion expressions —
                // the additive offset only makes sense for runtime value expressions
                // like '25degC', not for defining conversion factors.
                if entry.offset.is_some() {
                    diagnostics.push(
                        Diagnostic::error(format!(
                            "affine (offset) unit '{}' cannot be used in unit conversion expressions; \
                             offset units are only valid in value expressions like '25{}'",
                            unit, unit
                        ))
                        .with_label(DiagnosticLabel::new(expr.span, "offset unit used in conversion")),
                    );
                    return None;
                }
                let si = value * entry.factor;
                if !si.is_finite() {
                    diagnostics.push(
                        Diagnostic::error("overflow in unit conversion expression")
                            .with_label(DiagnosticLabel::new(expr.span, "result is not finite")),
                    );
                    return None;
                }
                Some(si)
            } else if let Some((scalar_val, _dim)) = unit_to_scalar(*value, unit) {
                if let Value::Scalar { si_value, .. } = scalar_val {
                    Some(si_value)
                } else {
                    diagnostics.push(
                        Diagnostic::error(format!(
                            "internal error: unit_to_scalar returned unexpected value variant for unit '{}'; please report this",
                            unit
                        ))
                        .with_label(DiagnosticLabel::new(expr.span, "unexpected value variant")),
                    );
                    None
                }
            } else {
                diagnostics.push(
                    Diagnostic::error(format!(
                        "unknown unit '{}' in unit conversion expression",
                        unit
                    ))
                    .with_code(DiagnosticCode::UnknownUnit)
                    .with_label(DiagnosticLabel::new(expr.span, "unrecognized unit")),
                );
                None
            }
        }
        _ => {
            diagnostics.push(
                Diagnostic::error(
                    "non-constant expression in unit conversion: only numeric literals, \
                     arithmetic, and quantity literals are allowed",
                )
                .with_label(DiagnosticLabel::new(expr.span, "non-constant expression")),
            );
            None
        }
    }
}

/// Compile a `UnitDecl` into a `UnitEntry`.
///
/// Resolves the dimension type, evaluates conversion and offset expressions,
/// and computes a content hash. Returns `None` if the dimension type is unknown
/// or if a conversion/offset expression fails to evaluate as a constant.
pub(crate) fn compile_unit(
    decl: &reify_ast::UnitDecl,
    registry: &UnitRegistry,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<UnitEntry> {
    let dimension = resolve_dimension_type(&decl.dimension_type, diagnostics)?;
    let factor = if let Some(expr) = &decl.conversion {
        evaluate_const_expr(expr, registry, diagnostics)? // eval failed; diagnostic already emitted
    } else {
        1.0 // base unit with no conversion expression
    };
    // Defense-in-depth: reject zero and non-finite factors at the compile_unit level.
    // A zero factor destroys unit information (all values map to the same SI value).
    // A non-finite factor poisons all downstream computations.
    if !factor.is_finite() || factor == 0.0 {
        let msg = if factor == 0.0 {
            format!(
                "unit '{}' has zero conversion factor; factor must be finite and non-zero",
                decl.name
            )
        } else {
            format!(
                "unit '{}' has non-finite conversion factor ({}); factor must be finite and non-zero",
                decl.name, factor
            )
        };
        diagnostics.push(
            Diagnostic::error(msg).with_label(DiagnosticLabel::new(decl.span, "invalid factor")),
        );
        return None;
    }
    let offset = if let Some(expr) = &decl.offset {
        Some(evaluate_const_expr(expr, registry, diagnostics)?) // eval failed; diagnostic already emitted
    } else {
        None // non-affine unit with no offset
    };
    // Defense-in-depth: reject non-finite offset values.
    if let Some(off) = offset
        && !off.is_finite()
    {
        diagnostics.push(
            Diagnostic::error(format!(
                "unit '{}' has non-finite offset ({}); offset must be finite",
                decl.name, off
            ))
            .with_label(DiagnosticLabel::new(decl.span, "invalid offset")),
        );
        return None;
    }
    // Content hash: name + dimension bits + factor + offset
    let hash = {
        let dim_bytes: Vec<u8> = dimension
            .0
            .iter()
            .flat_map(|r| {
                let num = r.num().to_le_bytes();
                let den = r.den().to_le_bytes();
                [num[0], num[1], den[0], den[1]]
            })
            .collect();
        let mut h = ContentHash::of_str(&decl.name)
            .combine(ContentHash::of(&dim_bytes))
            .combine(ContentHash::of(&factor.to_bits().to_le_bytes()));
        if let Some(off) = offset {
            h = h.combine(ContentHash::of(&off.to_bits().to_le_bytes()));
        }
        h
    };
    Some(UnitEntry {
        name: decl.name.clone(),
        dimension,
        factor,
        offset,
        is_pub: decl.is_pub,
        span: decl.span,
        content_hash: hash,
        source_module: None,
    })
}

// --- Type resolution ---

/// Resolve a type name to a `Type`.
///
/// Named-dimension lookups delegate to `reify_types::NAMED_DIMENSIONS` (the single source of
/// truth shared with `resolve_dimension_type`). Future named-dimension additions only require a
/// one-line append to that table. `"Dimensionless"` is special-cased here — as in
/// `resolve_dimension_type` — because it is intentionally absent from `NAMED_DIMENSIONS`.
pub(crate) fn resolve_type_name(name: &str) -> Option<Type> {
    match name {
        // NOTE: bare "Scalar" (no type arg) is intentionally absent here.
        // It previously resolved to Some(Type::length()) as an M1 default, but that default
        // was removed in task 4375 γ (E_BARE_SCALAR).  Bare `Scalar` now triggers a hard error
        // in resolve_type_expr and returns Some(Type::Error) (poison sentinel).
        // Parameterised `Scalar<Q>` continues to resolve through resolve_parameterized_builtin_type.
        "Solid" => Some(Type::Geometry), // Surface-syntax alias for the geometry-handle type
        "Geometry" => Some(Type::Geometry), // Canonical surface spelling of the geometry-handle type (Solid is the legacy alias)
        "DatumRef" => Some(Type::Geometry), // datum-reference handle aliases the geometry-handle type (PRD §8 Q1 / task #3116)
        // Topology-selector builtin type names (PRD §4.4 / task 4117 β).
        // Fully-qualified path required: `use super::*` brings the *reify_ir* SelectorKind
        // (Face/Point/Edge) into scope, but Type::Selector requires *reify_core::ty::SelectorKind*
        // (Face/Edge/Body). The two enums share Face/Edge variants but Body vs Point differ.
        "FaceSelector" => Some(Type::Selector(reify_core::ty::SelectorKind::Face)),
        "EdgeSelector" => Some(Type::Selector(reify_core::ty::SelectorKind::Edge)),
        "BodySelector" => Some(Type::Selector(reify_core::ty::SelectorKind::Body)),
        // Task 4368 — 0-D vertex selector param annotation.
        "VertexSelector" => Some(Type::Selector(reify_core::ty::SelectorKind::Vertex)),
        // Kind-agnostic selector param annotation (PRD §4.2/§11.1, task 4369/A2).
        // Bare "Selector" resolves to Type::AnySelector so a param declared as
        // `target : Selector` accepts a Selector value of ANY concrete kind
        // (Face/Edge/Body), while single-kind params (FaceSelector etc.) keep
        // exact-kind checking.  resolve_type_with_aliases inherits this arm
        // automatically since it delegates to resolve_type_name for builtin names.
        "Selector" => Some(Type::AnySelector),
        // Datum-receiver type names (task 4382 / β; see esc-4382-157). β owns
        // `Direction`; Axis/Plane/Frame are the foundational datum-receiver
        // vocabulary (adjacent to the geometry-transforms PRD) so default-less
        // params like `param a : Axis` type-check without a value constructor.
        // `Frame` resolves to the 3D frame `Type::Frame(3)`.
        "Direction" => Some(Type::Direction),
        "Axis" => Some(Type::Axis),
        "Plane" => Some(Type::Plane),
        "Frame" => Some(Type::Frame(3)),
        // Geometric-relation directive type (geometric-relations γ, task 4383).
        // `fn concentric(...) -> Relation` and `param r : Relation` type-check;
        // a relation is a DOF-removal directive (no truth value), distinct from
        // Bool. Evaluates to Value::Undef until ζ supplies the relate-solve.
        "Relation" => Some(Type::Relation),
        // Rigid-transform type-name surface (task 4577).
        // Type::Transform(3) is the landed rigid-pose substrate (rotation +
        // translation) — see crates/reify-core/src/ty.rs:305/462.  Surfacing the
        // bare "Transform3" name makes `pub type Pose3 = Transform3` and
        // `param : Transform3` annotations resolvable.  "Frame3" is intentionally
        // absent (the Frame datum is spelled `Frame`), as is
        // "AffineMap3" (no surface demand).
        "Transform3" => Some(Type::Transform(3)),
        // Orientation type-name surface (task 6384).  WHY: without an arm here
        // `stdlib/joints.ri`'s `with orientation: Orientation` degrades to
        // `Type::Error` and the joint DOF self-check is silently SKIPPED.
        // Full rationale — defect chain, both spellings, the shadowing it
        // accepts, the `W_RESERVED_TYPE_NAME` widening it causes — is stated
        // ONCE in the "Orientation type-name resolution" header of this file's
        // `mod tests`.  Keep it there.
        "Orientation" | "Orientation3" => Some(Type::Orientation(3)),
        "Bool" => Some(Type::Bool),
        "Int" => Some(Type::Int),
        "Real" => Some(Type::dimensionless_scalar()),
        "String" => Some(Type::String),
        // "Dimensionless" is intentionally absent from NAMED_DIMENSIONS (canonical_name returns
        // None for it); mirror the special-case used in resolve_dimension_type.
        "Dimensionless" => Some(Type::Scalar {
            dimension: DimensionVector::DIMENSIONLESS,
        }),
        // All named-dimension singletons: delegate to the shared NAMED_DIMENSIONS table so
        // future additions require only a one-line change there.
        _ => reify_core::NAMED_DIMENSIONS
            .iter()
            .find(|(_, n)| *n == name)
            .map(|(dim, _)| Type::Scalar { dimension: *dim }),
    }
}

/// Resolve a type name, also checking type parameter names.
/// Returns `Type::TypeParam(name)` if the name matches a known type parameter.
pub(crate) fn resolve_type_with_params(
    name: &str,
    type_param_names: &HashSet<String>,
) -> Option<Type> {
    if let Some(ty) = resolve_type_name(name) {
        return Some(ty);
    }
    if type_param_names.contains(name) {
        return Some(Type::TypeParam(name.to_string()));
    }
    None
}

/// Resolve a type name, checking builtins, type parameters, the alias
/// registry, structure names, and finally trait names.
///
/// This is the primary type resolution function when aliases are available.
/// Falls through: builtins → type params → alias registry → structure names → trait names.
///
/// Structure-name resolution runs BEFORE trait-name fallback so that a name
/// bound to a concrete structure template (e.g. stdlib `Material`) resolves
/// to `Type::StructureRef`, not `Type::TraitObject`. Trait-name resolution is
/// LAST so existing sources that happened to reuse a name present in the
/// builtin/alias/generic-param/structure namespaces keep their prior
/// resolution behavior; trait names only resolve when no earlier kind matches.
///
/// Regression oracle for the builtin-before-alias half of this ordering:
/// `tests::builtin_dimension_shadows_same_named_alias_with_different_dimension`
/// (task #5892).
///
/// Caller-side override (task #5429): this function itself is unconditional, but
/// [`resolve_type_expr`] may REPLACE a `Type::StructureRef`
/// result with `Type::Enum` for a bare name held by the context's
/// [`EnumShadow`] — a user enum (local or imported) `enum N` shadowing
/// a same-named lower-tier `structure def N`. Only the structure arm is
/// overridable; the builtin / type-param / alias arms return before it and the
/// trait arm is not eligible, so the documented chain above is otherwise
/// unchanged. Do NOT move that check into this body: it cannot see `type_args`
/// here, and collapsing the applied `N<Args>` form to `Type::Enum` breaks the
/// generic-enum `Applied` path
/// (`tests::applied_form_is_not_shadowed`).
///
/// # Unresolved non-parametric aliases are deferred, not a dead end (task 6259)
///
/// The alias arm below matches only an entry that already carries a
/// `resolved_type`. An alias whose body names an ENTITY (enum / structure def /
/// occurrence def / trait) cannot be resolved by the alias DFS — that phase runs
/// before those name sets exist — so it reaches this function with
/// `resolved_type: None` and falls through to `None` here. That is NOT the end
/// of the road: [`resolve_type_expr`] catches exactly that
/// case afterwards and re-resolves the stored `type_expr` body at the use site,
/// where all four namespaces are in scope. Callers that invoke this function
/// DIRECTLY rather than through `resolve_type_expr` (e.g. `functions.rs`'s
/// `resolve_field_type_name`) do not get that deferral.
///
/// Hygiene caveat: that deferral re-resolves the body in an EMPTY type/dim
/// parameter scope, never the use site's. A type alias is always a top-level
/// declaration, so a non-parametric one's body cannot name a type or dimension
/// parameter; resolving it in the caller's scope would be capture.
pub(crate) fn resolve_type_with_aliases(name: &str, rctx: &ResolutionCtx) -> Option<Type> {
    if let Some(ty) = resolve_type_with_params(name, rctx.type_params) {
        return Some(ty);
    }
    // Check alias registry for non-parameterized aliases
    if let Some(alias_entry) = rctx.aliases.lookup(name)
        && let Some(ref resolved) = alias_entry.resolved_type
    {
        return Some(resolved.clone());
    }
    // Structure-name resolution (before trait fallback): `param material : Material`
    // where `Material` is a structure def resolves to Type::StructureRef("Material").
    // This takes precedence over trait-name fallback so that the canonical
    // first-class Material struct wins over any same-named trait (task 1876).
    if rctx.is_structure(name) {
        return Some(Type::StructureRef(name.to_string()));
    }
    // Trait-name fallback (last in precedence): `param m : MaterialSpec` where
    // `MaterialSpec` is a trait name resolves to Type::TraitObject("MaterialSpec").
    if rctx.traits.contains(name) {
        return Some(Type::TraitObject(name.to_string()));
    }
    None
}

/// Resolve a bare assoc-type name against the in-scope assoc-type map.
///
/// Called from two sites:
/// - `entity.rs`'s first-pass `Param` arm — as a fallback when
///   `resolve_type_expr` returns `None` and the type expression is a
///   bare `Named` (empty `type_args`).
/// - `conformance/checker.rs`'s `check_phase_resolve_structure_members` — the
///   identical fallback in the conformance member-type resolution closure.
///
/// The `assoc_type_scope` maps each declared assoc-type name to its resolved
/// concrete `Type` (structure own-binding wins over trait default; both are
/// collected before the first pass / before `check_phase_resolve_structure_members`
/// is called). The `declared_assoc_names` set contains every assoc-type name
/// declared by conformed traits, used to suppress the `UnresolvedType` cascade for
/// declared-but-unbound required types: returning `Some(Type::Error)` poisons
/// downstream checks with the compiler's standard "error type" sentinel while
/// leaving the single root-cause `TraitAssocTypeNotBound` diagnostic (emitted
/// by conformance) as the sole user-visible error. (task 3973 ιγ)
///
/// Return value:
/// - `Some(ty)`: name is in the scope — use this type.
/// - `Some(Type::Error)`: name is declared in a trait but not bound — poison
///   (anti-cascade: caller must NOT emit `UnresolvedType`).
/// - `None`: name is unrelated to assoc types — caller falls through to its
///   existing unresolved-type handling.
pub(crate) fn resolve_assoc_type_name(
    name: &str,
    assoc_type_scope: &HashMap<String, Type>,
    declared_assoc_names: &HashSet<String>,
) -> Option<Type> {
    if let Some(ty) = assoc_type_scope.get(name) {
        return Some(ty.clone());
    }
    if declared_assoc_names.contains(name) {
        // Declared-but-unbound required associated type: return the poison
        // sentinel so the caller skips `UnresolvedType` and the single
        // `TraitAssocTypeNotBound` from conformance remains the root cause.
        return Some(Type::Error);
    }
    None
}

/// Does conformed trait `trait_name` declare an associated type named `member`?
///
/// Scans the trait's `required_members` for a `RequirementKind::AssocType` with
/// the name, and its `defaults` for a `DefaultKind::AssocType` whose name
/// matches. This is the basis for both ambiguity counting (how many of a
/// structure's conformed traits declare `member`) and disambiguator validation
/// (does the qualifier trait actually declare `member`). (task 3974 ιₑ)
///
/// A trait absent from `trait_registry` answers `false` — it cannot declare the
/// member it does not define.
///
/// SCOPE LIMITATION (task 3974 ιₑ — trait refinement NOT handled; follow-up
/// esc-3974-201): this scans only the trait's OWN `required_members`/`defaults`,
/// not its transitive refinement closure (`CompiledTrait.refinements`). Reify
/// DOES support trait refinement (`trait HasSkin : HasMaterial { … }`), and
/// neither `CompiledTrait`'s member lists nor `TopologyTemplate.trait_bounds` are
/// flattened — inherited assoc types are materialised only at conformance-check
/// time by `trait_requirements::collect_all_requirements` (which walks
/// `.refinements` recursively). Consequently an assoc type inherited purely
/// through refinement (declared on a super-trait, never re-declared on the
/// directly-named bound) is INVISIBLE to this predicate: at the `declaring_traits`
/// site in [`resolve_qualified_assoc_type`] a valid `Beam::Material` would be
/// reported as "no associated type" rather than resolving; conversely, listing
/// both a child trait and its ancestor as explicit bounds could double-count and
/// spuriously flag ambiguity. This task's param-only signal/example use directly
/// declared assoc types. A correct fix must resolve declaration through the
/// refinement closure WITH per-origin dedup (the deduped-by-name
/// `collect_all_requirements` output collapses distinct origins, so it cannot by
/// itself answer the ambiguity question) — deferred to the esc-3974-201 follow-up.
fn trait_declares_assoc_type(
    trait_registry: &HashMap<String, &CompiledTrait>,
    trait_name: &str,
    member: &str,
) -> bool {
    let Some(compiled) = trait_registry.get(trait_name) else {
        return false;
    };
    compiled
        .required_members
        .iter()
        .any(|r| r.name == member && matches!(r.kind, RequirementKind::AssocType(_)))
        || compiled.defaults.iter().any(|d| {
            d.name.as_deref() == Some(member) && matches!(d.kind, DefaultKind::AssocType(_))
        })
}

/// Look up a compiled associated-type binding by `member` name on `template`.
///
/// Returns the bound [`Type`] (which may itself be `Type::Projection` if the
/// binding is symbolic — e.g. `type MotionValue = P::MotionValue` stores
/// `Projection{TypeParam("P"),"MotionValue"}`), or `Type::Error` when the
/// member is declared by a conformed trait but the structure never bound it
/// (declared-but-unbound). In the declared-but-unbound case the root-cause
/// `TraitAssocTypeNotBound` was already emitted at the producer, so this
/// returns the poison sentinel WITHOUT a new diagnostic (anti-cascade — mirrors
/// the `resolved_member` contract at resolve_qualified_assoc_type:781-789).
///
/// (task 4604 δ)
fn lookup_assoc_type_binding(template: &TopologyTemplate, member: &str) -> Type {
    template
        .assoc_types
        .iter()
        .find(|a| a.type_name == member)
        .map(|a| a.resolved.clone())
        .unwrap_or(Type::Error)
}

/// Resolve a type expression that appears as a type argument inside a
/// qualified-assoc base (e.g. `Prismatic` in `Coupling<Prismatic>::MotionValue`).
///
/// Handles the subset valid in this position:
/// - Bare `Named` with no type_args: type_param → `TypeParam`; known structure → `StructureRef`;
///   unknown name → emits `UnresolvedType` diagnostic and returns `Type::Error`.
/// - Applied `Named` with type_args: recursive → `Applied`
/// - All other shapes (integer literal, fn, etc.): → `Type::Error` (anti-cascade sentinel)
///
/// The unknown-name case now emits a diagnostic so that a typo'd structure name in a
/// type-arg position (e.g. `Coupling<Bogus>::MotionValue` where `Bogus` is undefined) is
/// reported rather than silently poisoning the whole projection to `Type::Error` with no
/// user-visible message. (task 4604 δ amendment — reviewer_comprehensive
/// robustness_missing_diagnostic)
///
/// `diagnostics` and `span` are threaded from `resolve_qualified_assoc_type`, which already
/// holds both. The sole production caller is updated accordingly.
///
/// (task 4604 δ)
fn resolve_type_arg_for_projection(
    type_expr: &reify_ast::TypeExpr,
    type_param_names: &HashSet<String>,
    template_registry: &HashMap<String, &TopologyTemplate>,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) -> Type {
    match &type_expr.kind {
        reify_ast::TypeExprKind::Named { name, type_args } => {
            if type_args.is_empty() {
                if type_param_names.contains(name.as_str()) {
                    Type::TypeParam(name.clone())
                } else if template_registry.contains_key(name.as_str()) {
                    Type::StructureRef(name.clone())
                } else {
                    // Unknown name: neither a type parameter nor a known structure.
                    // Emit a diagnostic so the user sees a clear error instead of a
                    // silent poison cascade. (reviewer_comprehensive robustness_missing_diagnostic)
                    diagnostics.push(
                        Diagnostic::error(format!(
                            "unknown type `{}` in projection type argument",
                            name
                        ))
                        .with_code(DiagnosticCode::UnresolvedType)
                        .with_label(DiagnosticLabel::new(
                            span,
                            format!("type `{}` is not a known structure or type parameter", name),
                        )),
                    );
                    Type::Error
                }
            } else {
                // Recursively applied: e.g. `Outer<Inner<X>>::Member`
                let args = type_args
                    .iter()
                    .map(|a| {
                        resolve_type_arg_for_projection(
                            a,
                            type_param_names,
                            template_registry,
                            diagnostics,
                            span,
                        )
                    })
                    .collect();
                Type::Applied {
                    name: name.clone(),
                    args,
                }
            }
        }
        // Non-Named type expressions (integer literal, function type, qualified-assoc,
        // etc.) are invalid as type arguments in this position.  Emit a diagnostic so
        // the user sees a clear error rather than a silent poison — mirrors the
        // unknown-name arm above.  (reviewer_comprehensive robustness_consistency)
        _ => {
            diagnostics.push(
                Diagnostic::error(
                    "type argument position requires a type name, not a complex type \
                     expression"
                        .to_string(),
                )
                .with_code(DiagnosticCode::UnresolvedType)
                .with_label(DiagnosticLabel::new(
                    span,
                    "expected a structure name or type parameter here",
                )),
            );
            Type::Error
        }
    }
}

/// Validate that `member` is a valid associated-type reference for `base_template`.
///
/// Checks:
/// - If `trait_name` is `None`: `member` must be declared by exactly one conformed
///   trait (zero → "no such associated type" error; two or more → ambiguous error).
/// - If `trait_name` is `Some(t)`: `base_template` must conform to `t`, and `t`
///   must declare `member` (FORK-G paren-qualifier validation).
///
/// Returns `true` if validation passed (caller may proceed to resolve `member`).
/// Returns `false` if validation failed; a diagnostic was already pushed to `diagnostics`.
///
/// This is the shared member-validation core used by both the applied-base path
/// (`Coupling<P>::M`) and the bare-structure-base path (`Beam::M`) in
/// [`resolve_qualified_assoc_type`] so diagnostic messages stay in sync.
/// (reviewer_comprehensive code_duplication)
///
/// NOTE: directly-named bounds with an OWN declaration of `member` only —
/// refinement-inherited assoc types are not seen here (see the SCOPE LIMITATION on
/// `trait_declares_assoc_type`; follow-up esc-3974-201).
fn validate_member_against_declaring_traits(
    base_template: &TopologyTemplate,
    base_name: &str,
    member: &str,
    trait_name: Option<&str>,
    trait_registry: &HashMap<String, &CompiledTrait>,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let declaring_traits: Vec<&str> = base_template
        .trait_bounds
        .iter()
        .filter(|t| trait_declares_assoc_type(trait_registry, t, member))
        .map(String::as_str)
        .collect();
    match trait_name {
        // Bare access (`Base::Member`): resolve only when exactly one conformed trait
        // declares `member`. Zero → no such associated type; two or more → ambiguous.
        None => match declaring_traits.len() {
            0 => {
                diagnostics.push(
                    Diagnostic::error(format!(
                        "structure `{base_name}` has no associated type `{member}`"
                    ))
                    .with_code(DiagnosticCode::UnresolvedType)
                    .with_label(DiagnosticLabel::new(
                        span,
                        format!("`{base_name}` has no associated type `{member}`"),
                    )),
                );
                false
            }
            n if n >= 2 => {
                let candidates = declaring_traits.join("`, `");
                diagnostics.push(
                    Diagnostic::error(format!(
                        "ambiguous associated type `{base_name}::{member}`: declared by \
                         traits `{candidates}`; qualify as `{base_name}::(<Trait>::{member})` \
                         to disambiguate"
                    ))
                    .with_code(DiagnosticCode::AmbiguousAssocType)
                    .with_label(DiagnosticLabel::new(
                        span,
                        format!("ambiguous; use `{base_name}::(<Trait>::{member})`"),
                    )),
                );
                false
            }
            _ => true, // exactly 1 declaring trait — validation passed
        },
        // FORK-G paren disambiguator (`Base::(Trait::Member)`): the qualifier must
        // name a trait `base_name` conforms to AND that declares `member`.
        Some(t) => {
            if !base_template.trait_bounds.iter().any(|b| b == t) {
                diagnostics.push(
                    Diagnostic::error(format!(
                        "structure `{base_name}` does not conform to trait `{t}` in qualified \
                         associated type `{base_name}::({t}::{member})`"
                    ))
                    .with_code(DiagnosticCode::UnresolvedType)
                    .with_label(DiagnosticLabel::new(
                        span,
                        format!("`{base_name}` does not conform to `{t}`"),
                    )),
                );
                return false;
            }
            if !trait_declares_assoc_type(trait_registry, t, member) {
                diagnostics.push(
                    Diagnostic::error(format!(
                        "trait `{t}` does not declare associated type `{member}` in qualified \
                         associated type `{base_name}::({t}::{member})`"
                    ))
                    .with_code(DiagnosticCode::UnresolvedType)
                    .with_label(DiagnosticLabel::new(
                        span,
                        format!("`{t}` has no associated type `{member}`"),
                    )),
                );
                return false;
            }
            true // Valid FORK-G qualifier
        }
    }
}

/// Resolve a qualified associated-type type-expr (`Base::Member`, or the FORK-G
/// paren-disambiguated `Base::(Trait::Member)`) to a concrete [`Type`], reading
/// iota-β's resolved associated-type table off the base structure's compiled
/// [`TopologyTemplate`]. (task 3974 ιₑ)
///
/// Caller-side fallback mirroring [`resolve_assoc_type_name`]: the generic
/// [`resolve_type_expr`] lacks the cross-structure
/// `template_registry` / `trait_registry`, so it keeps returning `None` for
/// `QualifiedAssoc`, and the entity.rs param `None =>` arm — which HAS the
/// registries in scope — calls this helper instead.
///
/// `base` must be a bare `Named` with no type args (the structure name). The
/// resolved `Type` comes from the single `template.assoc_types` entry keyed by
/// `member`: a structure binds each associated-type name exactly once, so every
/// valid trait qualifier resolves to the same `Type` — the qualifier is
/// disambiguation-only (matching the value-side `obj.(Trait::member)`
/// convention, FORK-G). Ambiguity is therefore a property of the trait
/// declarations (`trait_bounds` + `trait_registry`), not of the dedup-by-name
/// table.
///
/// Return value:
/// - `Some(ty)`: resolved to the bound associated type.
/// - `Some(Type::Error)`: the member is declared by a conformed trait but the
///   structure never bound it (declared-but-unbound). The root-cause
///   `TraitAssocTypeNotBound` was already emitted at the producer, so this returns
///   the `Type::Error` poison sentinel — exactly as [`resolve_assoc_type_name`]
///   does for the bare-name case — WITHOUT a new diagnostic, so the caller
///   suppresses a downstream type-mismatch cascade rather than mis-poisoning to a
///   concrete `Type::dimensionless_scalar()`.
/// - `None`: a genuine error (each path pushes its own diagnostic); the caller
///   poisons the param to `Type::Error` (the anti-cascade poison sentinel, task #4645).
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_qualified_assoc_type(
    base: &reify_ast::TypeExpr,
    trait_name: Option<&str>,
    member: &str,
    span: SourceSpan,
    template_registry: &HashMap<String, &TopologyTemplate>,
    trait_registry: &HashMap<String, &CompiledTrait>,
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    let type_param_names = rctx.type_params;
    // base must be a bare structure name (`Named` with no type args). The
    // lowering always produces this shape; the guarded arms give a defined
    // diagnostic should a future grammar extension produce something else.
    let reify_ast::TypeExprKind::Named {
        name: base_name,
        type_args,
    } = &base.kind
    else {
        diagnostics.push(
            Diagnostic::error(
                "qualified associated-type base must be a structure name".to_string(),
            )
            .with_code(DiagnosticCode::UnresolvedType)
            .with_label(DiagnosticLabel::new(span, "expected a structure name here")),
        );
        return None;
    };
    if !type_args.is_empty() {
        // Applied base (e.g. `Coupling<Prismatic>::MotionValue`): resolve each type arg
        // in the local structure/type-param context, construct `Type::Applied`, wrap in
        // `Type::Projection`, and reduce via `normalize_type`. (task 4604 δ, PRD §4.3)
        let args: Vec<Type> = type_args
            .iter()
            .map(|arg_expr| {
                resolve_type_arg_for_projection(
                    arg_expr,
                    type_param_names,
                    template_registry,
                    diagnostics,
                    span,
                )
            })
            .collect();

        // Unknown base: emit a user-visible diagnostic (symmetric with the bare-base
        // path's unknown-structure guard below). Previously this silently fell through
        // to `normalize_type`, which returned `Type::Error` with no message — a
        // typo'd generic base name gave the user no indication of the error.
        // (reviewer_comprehensive robustness_missing_diagnostic)
        let Some(base_template) = template_registry.get(base_name.as_str()) else {
            diagnostics.push(
                Diagnostic::error(format!(
                    "unknown structure `{base_name}` in qualified associated type \
                     `{base_name}::{member}`"
                ))
                .with_code(DiagnosticCode::UnresolvedType)
                .with_label(DiagnosticLabel::new(span, "unknown structure")),
            );
            return None;
        };
        // Member/trait validation — delegates to the shared helper so the
        // zero/ambiguous/FORK-G diagnostic strings are not duplicated.
        // (reviewer_comprehensive code_duplication)
        if !validate_member_against_declaring_traits(
            base_template,
            base_name,
            member,
            trait_name,
            trait_registry,
            span,
            diagnostics,
        ) {
            return None;
        }

        let projection = Type::Projection {
            base: Box::new(Type::Applied {
                name: base_name.clone(),
                args,
            }),
            member: member.to_string(),
        };
        return Some(normalize_type(
            &projection,
            template_registry,
            diagnostics,
            span,
        ));
    }

    // A type-parameter base (`T::Material`) is legitimately symbolic: no concrete
    // structure binding exists at the definition site, but the association is valid
    // and will be reducible once concrete args are supplied at a call site.
    // Return an IRREDUCIBLE `Projection{TypeParam, member}` — normalize_type leaves
    // it unchanged (TypeParam arm). (task 4604 δ, PRD §4.3 / §0 reversal)
    if type_param_names.contains(base_name.as_str()) {
        return Some(Type::Projection {
            base: Box::new(Type::TypeParam(base_name.clone())),
            member: member.to_string(),
        });
    }

    // The base structure must already be compiled (source order: prelude + earlier
    // local structures). A miss is an unknown or forward-referenced structure.
    let Some(template) = template_registry.get(base_name.as_str()) else {
        diagnostics.push(
            Diagnostic::error(format!(
                "unknown structure `{base_name}` in qualified associated type \
                 `{base_name}::{member}`"
            ))
            .with_code(DiagnosticCode::UnresolvedType)
            .with_label(DiagnosticLabel::new(span, "unknown structure")),
        );
        return None;
    };

    // Member/trait validation — shared with applied-base path via helper to avoid
    // duplicating the zero/ambiguous/FORK-G diagnostic strings.
    // (reviewer_comprehensive code_duplication)
    if !validate_member_against_declaring_traits(
        template,
        base_name,
        member,
        trait_name,
        trait_registry,
        span,
        diagnostics,
    ) {
        return None;
    }

    // The single resolved `Type` bound to `member`. A structure binds each
    // associated-type name exactly once, so this is independent of the qualifier.
    //
    // Declared-but-unbound: `TraitAssocTypeNotBound` was emitted at the producer;
    // `lookup_assoc_type_binding` returns `Type::Error` without a second diagnostic
    // (anti-cascade). See `lookup_assoc_type_binding` (δ).
    //
    // The binding may itself be a symbolic `Type::Projection` (the build side stores
    // a `Projection` for ANY QualifiedAssoc RHS, including non-generic structures
    // whose binding chains through a concrete structure). `normalize_type` reduces it
    // so a bare reference (`S::X`) does not leak an un-reduced Projection node
    // downstream. (esc-4604-4)
    Some(normalize_type(
        &lookup_assoc_type_binding(template, member),
        template_registry,
        diagnostics,
        span,
    ))
}

/// Resolve a simple name to a `Type::Enum` if it names one of the [`EnumTable::nameable`] enums;
/// `None` otherwise.
///
/// Does NOT perform builtin/alias/trait fallback — use `resolve_type_with_aliases` first
/// and chain with `.or_else(|| resolve_enum_type(...))`.
///
/// # Hot-path note
///
/// This function performs an O(N) scan over `enum_defs` on every call.
/// In tight loops iterating over many type expressions (e.g. `check_trait_conformance`'s
/// `structure_members` filter_map), callers should instead build a `HashSet<&str>` once
/// before the loop and use `set.contains(name).then(|| Type::Enum(name.to_string()))`
/// directly — the same lookup but O(1) per call.  This helper remains the right choice
/// at callsites that resolve a single name.
pub(crate) fn resolve_enum_type(name: &str, enum_defs: &EnumTable) -> Option<Type> {
    if enum_defs.nameable().any(|e| e.name == name) {
        Some(Type::Enum(name.to_string()))
    } else {
        None
    }
}

/// The enum `name` under the binding `sigma`: the plain `Type::Enum` when the
/// enum declares no type parameters, its `Type::Applied` otherwise.
fn enum_type(name: &str, sigma: &Sigma) -> Type {
    if sigma.args().is_empty() {
        Type::Enum(name.to_string())
    } else {
        Type::Applied {
            name: name.to_string(),
            args: sigma.args().to_vec(),
        }
    }
}

/// The enum `name` with `args` bound against its declared `type_params` by
/// `type_args::bind_type_args` (task 9358 α₁): [`enum_type`] of the binding
/// (padded with the trailing defaults), or the one coded arity error pushed and
/// `Type::Error`, never an erased `Type::Enum`.
fn bind_enum_annotation(
    name: &str,
    type_params: &[reify_ir::TypeParam],
    args: Vec<Type>,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) -> Type {
    let ctor = TypeCtor {
        kind: TypeCtorKind::Enum,
        name,
    };
    match bind_type_args(TypeArity::Declared(type_params), args, ctor, span) {
        Ok(sigma) => enum_type(name, &sigma),
        Err(diagnostic) => {
            diagnostics.push(diagnostic);
            Type::Error
        }
    }
}

/// Resolve an enum annotation written with no type arguments.
///
/// A non-generic enum is `Type::Enum(name)`. A generic enum is filled from its
/// declared defaults when every type parameter has one, and is otherwise the
/// coded arity error and `Type::Error` (docs/prds/v0_6/generic-enum-type-arg-retention.md
/// §6 R2(b), R3). The one binder decides both (task 9358 α₁).
pub(crate) fn resolve_argless_enum_annotation(
    name: &str,
    type_params: &[reify_ir::TypeParam],
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) -> Type {
    bind_enum_annotation(name, type_params, Vec::new(), diagnostics, span)
}

/// Resolve the enum annotation `name<type_args>` against the enum's declared
/// `type_params`, for a caller that found the enum itself (the conformance
/// checker, whose enum read includes hidden enums).
///
/// Each type argument resolves with `rctx`'s type parameters, none of them
/// dimension-kinded; an unresolved one is `Type::Error`. The arguments are then
/// bound by [`bind_enum_annotation`]: the padded enum type, or the coded arity
/// error and `Type::Error`. No arguments is [`resolve_argless_enum_annotation`].
pub(crate) fn resolve_enum_type_with_args(
    name: &str,
    type_params: &[reify_ir::TypeParam],
    type_args: &[reify_ast::TypeExpr],
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) -> Type {
    let arg_ctx = rctx.without_dim_params();
    let args: Vec<Type> = type_args
        .iter()
        .map(|arg_expr| resolve_type_expr(arg_expr, &arg_ctx, diagnostics).unwrap_or(Type::Error))
        .collect();
    bind_enum_annotation(name, type_params, args, diagnostics, span)
}

/// Controls whether [`resolve_type_alias_expr`] propagates inner-arg
/// diagnostics from a failed [`resolve_parameterized_builtin_type`] call or
/// discards them.
///
/// - [`Propagate`][AliasInnerDiagPolicy::Propagate]: non-parametric alias body
///   (e.g. `type Bad = Scalar<NotADim>`); no later instantiation step will
///   re-emit the errors, so they must surface immediately.
/// - [`Defer`][AliasInnerDiagPolicy::Defer]: parametric alias body
///   (e.g. `type Bad<Q> = Scalar<Q>`); the alias body is re-resolved at each
///   use site via `resolve_type_alias_expr_with_subst`, whose builtins go
///   through the alias-body path of [`resolve_parameterized_builtin_type`]
///   and emit inner-arg diagnostics on the substituted body.  See task #2766.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AliasInnerDiagPolicy {
    /// Propagate inner-arg errors — non-parametric alias, no instantiation step.
    Propagate,
    /// Discard inner-arg errors — parametric alias, errors re-emitted at instantiation.
    Defer,
}

/// Propagate-gate helper shared by the two inner-diagnostics check sites in
/// [`resolve_type_alias_expr`]: the builtin-parametric branch (task #2841) and
/// the user-parametric branch (task #2843).
///
/// When `policy` is [`AliasInnerDiagPolicy::Propagate`] and `tmp_diags` is
/// non-empty, the diagnostics are moved into `diagnostics` and `None` is
/// returned; the `?` at each call site then short-circuits the enclosing
/// function with `None`.  Otherwise (Defer policy, or empty tmp_diags), the
/// vector is dropped and `Some(())` is returned so execution continues.
///
/// Ownership of `tmp_diags` is taken because the vector is either consumed via
/// `extend` (Propagate path) or dropped (Defer / empty path) — the caller has
/// no use for it after this point.
fn propagate_inner_diags_if_needed(
    policy: AliasInnerDiagPolicy,
    tmp_diags: Vec<Diagnostic>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<()> {
    if policy == AliasInnerDiagPolicy::Propagate && !tmp_diags.is_empty() {
        diagnostics.extend(tmp_diags);
        None
    } else {
        Some(())
    }
}

/// Resolve a type alias's RHS `TypeExpr` to a `Type`.
///
/// Handles three cases:
/// 1. Simple name → resolved via builtins then alias registry
/// 2. Dimensional binary op (`*`, `/`) → recursively resolve operands to
///    DimensionVectors, combine with mul/div, return `Type::Scalar { dimension }`
/// 3. Unknown → returns None
///
/// When `resolve_parameterized_builtin_type` returns `None` (failed resolution),
/// `inner_diag_policy` controls whether inner-arg diagnostics are surfaced —
/// see [`AliasInnerDiagPolicy`] for the two variants and their rationale.
///
/// `rctx` is the alias DFS's context: the registry being built and the
/// module's enum shadow, with no structure, trait or parameter in scope (a
/// deferral, documented in the arms below).
pub(crate) fn resolve_type_alias_expr(
    type_expr: &reify_ast::TypeExpr,
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
    inner_diag_policy: AliasInnerDiagPolicy,
) -> Option<Type> {
    let alias_registry = rctx.aliases;
    match &type_expr.kind {
        reify_ast::TypeExprKind::DimensionalOp { op, left, right } => {
            // Dimensional binary operator: left OP right.
            //
            // Resolve both operands into a TEMPORARY diagnostics vec so that
            // inner_diag_policy is honoured — when either operand is an unbound
            // type param (e.g. `Q` in `Rate<Q> = Q / Time`), the resolution
            // fails and the error must be DEFERRED (discarded at def-site, re-
            // emitted at use-site instantiation) rather than surfacing immediately.
            //
            // This mirrors the existing Named-arm pattern (see `propagate_inner_
            // diags_if_needed` calls below) and fixes the gap where the old
            // direct-pass code emitted a spurious "cannot resolve 'Q' to a
            // dimension type" Error under `Defer` policy, breaking `load_stdlib()`
            // when `Rate<Q>` was added to units.ri.  Non-parametric dimensional
            // aliases (e.g. `Velocity = Length / Time`) continue to surface errors
            // immediately because `resolve_alias_dfs` passes `Propagate` for
            // aliases with no type params.
            let mut tmp_diags: Vec<Diagnostic> = Vec::new();
            let left_dim =
                resolve_type_alias_expr_to_dimension(left, alias_registry, None, &mut tmp_diags);
            let right_dim =
                resolve_type_alias_expr_to_dimension(right, alias_registry, None, &mut tmp_diags);
            match (left_dim, right_dim) {
                (Some(ld), Some(rd)) => {
                    // Both succeeded: real errors (if any from partial resolution
                    // side-effects) still surface.
                    diagnostics.extend(tmp_diags);
                    let result_dim = if matches!(op, reify_ast::DimOp::Mul) {
                        ld.mul(&rd)
                    } else {
                        ld.div(&rd)
                    };
                    Some(Type::Scalar {
                        dimension: result_dim,
                    })
                }
                _ => {
                    // Either operand failed: propagate or discard per policy.
                    propagate_inner_diags_if_needed(inner_diag_policy, tmp_diags, diagnostics)?;
                    None
                }
            }
        }
        reify_ast::TypeExprKind::Named { name, type_args } => {
            // Check for parameterized builtin types (List<T>, Set<T>, Map<K,V>,
            // Option<T>, Scalar<Q>, Vector3<Q>, Point3<Q>, Tensor<…>, Matrix<…>).
            // Pass empty structure/trait name sets: this DFS runs before traits and
            // structures are compiled, so trait-name fallback must NOT fire here.
            //
            // Use a temporary diagnostics vector so failed-resolution inner-arg
            // errors can be propagated or discarded per inner_diag_policy —
            // see AliasInnerDiagPolicy for the full rationale.
            if !type_args.is_empty() {
                let mut tmp_diags = Vec::new();
                // Alias DFS: no structure, trait or parameter in scope.
                if let Some(ty) = resolve_parameterized_builtin_type(
                    name,
                    type_args,
                    rctx,
                    None,
                    &mut tmp_diags,
                    type_expr.span,
                ) {
                    diagnostics.extend(tmp_diags);
                    return Some(ty);
                }
                // A builtin row that matched and failed has pushed its
                // diagnostics here unless an inner full-type slot failed
                // silently (see resolve_parameterized_builtin_type's doc);
                // the policy surfaces or discards them (tasks #2841 / #2843).
                propagate_inner_diags_if_needed(inner_diag_policy, tmp_diags, diagnostics)?;
            }
            // Check for user-defined parameterized alias instantiation.
            // Use temporary diagnostics: during DFS pre-pass, type args may
            // contain unresolved type params (e.g. Container<T>) — we must not
            // emit errors for those; the alias body will be fully resolved at
            // instantiation time via resolve_type_alias_expr_with_subst.
            //
            // Trait-name resolution is NOT applied during alias DFS: trait
            // names aren't known until compile_trait has populated the trait
            // registry, which happens after alias resolution. Pass an empty
            // trait-name set so alias bodies resolve only against builtins
            // and the alias registry here.
            //
            // These empty sets reach the alias body as the use site's empty
            // namespaces (task 6477). That is the SAME deferral the
            // sets below document, not an oversight left behind when the use
            // site started forwarding its real namespaces — the names do not
            // exist yet at this point in the phase order, so there is nothing
            // to forward. Do not "fix" this to pass real sets.
            if !type_args.is_empty()
                && let Some(alias_entry) = alias_registry.lookup(name)
                && !alias_entry.type_params.is_empty()
            {
                let mut tmp_diags = Vec::new();
                let bound = resolve_parameterized_alias(
                    alias_entry,
                    type_args,
                    rctx,
                    &mut tmp_diags,
                    0,
                    // The DFS resolves a body of THIS module, so this
                    // module's own span is the right anchor.
                    type_expr.span,
                );
                // `Type::Error` is the binder's verdict on a wrong argument
                // count, its diagnostic in `tmp_diags`. Under Propagate the
                // body is the Error and the diagnostic surfaces here, so
                // `type Bad = P<Int, Int>` stays loud at its definition and
                // no use site reports it again. Under Defer the body stays
                // unresolved (`None`, its diagnostic discarded) rather than
                // being stored as the Error. It may not fall to the
                // simple-name tail below, which answers `P`'s own body when
                // that body resolved whole (`type P<T> = List<Length>`), so
                // `W` would silently become it. The use-site instantiation
                // (A2 in resolve_type_alias_expr_with_subst) reports the coded
                // error once, at the use span.
                match bound {
                    Some(ty) if ty.is_error() => {
                        if inner_diag_policy == AliasInnerDiagPolicy::Propagate {
                            let _ = propagate_inner_diags_if_needed(
                                inner_diag_policy,
                                tmp_diags,
                                diagnostics,
                            );
                            return Some(ty);
                        }
                        return None;
                    }
                    Some(ty) => return Some(ty),
                    None => {}
                }
                // see AliasInnerDiagPolicy: propagate iff Propagate.
                //
                // When tmp_diags is non-empty, resolve_parameterized_alias matched the
                // user-defined alias but failed to resolve an inner type arg (e.g.
                // `type Bad = Wrapper<NotAType>` emits "unresolved type argument
                // 'NotAType' for alias 'Wrapper'").  Under Propagate (non-parametric
                // callers), surface the errors and return None so the alias entry stays
                // unresolved — falling through to the simple-name lookup below would
                // silently bind to any `resolve_type_name` default and produce a
                // wrong-type cascade at use sites (see task #2843).
                // Under Defer (parametric callers), inner-arg diagnostics about
                // unresolved type params (e.g. `T`) are expected and must be discarded;
                // substitution at use-site instantiation via resolve_type_alias_expr_with_subst
                // will resolve them correctly.
                propagate_inner_diags_if_needed(inner_diag_policy, tmp_diags, diagnostics)?;
                // Defer: silently return None — deferred to instantiation time
            }
            // Simple name: check builtins, then alias registry.
            //
            // The empty structure/trait sets are a deliberate DEFERRAL, not a
            // limitation (task 6259). Structures, traits and enums are not
            // compiled yet at this point in the phase order, so a body naming an
            // entity — `type AL = SomeEnum` / `= SomeStructureDef` /
            // `= SomeOccurrenceDef` / `= SomeTrait` — legitimately returns `None`
            // here and the entry stays `resolved_type: None`. It is NOT dropped:
            // the raw body is retained in `TypeAliasEntry::type_expr` (stored
            // unconditionally by `resolve_alias_dfs` for every alias, parametric
            // or not), and `resolve_type_expr` re-resolves it
            // at each use site, where all four namespaces are finally in scope.
            // So do NOT "fix" this by threading name sets in — that would require
            // reordering `phase_aliases` against the names/enums phases.
            resolve_type_with_aliases(name, rctx)
        }
        reify_ast::TypeExprKind::IntegerLiteral(n) => {
            diagnostics.push(
                Diagnostic::error(format!(
                    "integer literal `{}` is only allowed as a type argument of `Tensor` or `Matrix`",
                    n
                ))
                .with_label(DiagnosticLabel::new(type_expr.span, "integer literal not allowed in this position")),
            );
            None
        }
        // Arrow / function type `(T) -> U` (task 4595): recurse over params +
        // return via this same alias-DFS resolver and build `Type::Function`.
        // `?` short-circuits to None if any sub-part is unresolvable (e.g. a free
        // type var at DFS time, before type params are in scope) — deferred just
        // like an unresolved Named alias body.
        reify_ast::TypeExprKind::Function {
            params,
            return_type,
        } => {
            let mut resolved_params = Vec::with_capacity(params.len());
            for p in params {
                resolved_params.push(resolve_type_alias_expr(
                    p,
                    rctx,
                    diagnostics,
                    inner_diag_policy,
                )?);
            }
            let resolved_return =
                resolve_type_alias_expr(return_type, rctx, diagnostics, inner_diag_policy)?;
            Some(Type::Function {
                params: resolved_params,
                return_type: Box::new(resolved_return),
            })
        }
        // Auto type-args (e.g. `auto: Seal`) cannot be resolved to a concrete type here;
        // `auto:` is resolved only at sub-component call-sites (auto_type_param_phase.rs).
        reify_ast::TypeExprKind::Auto { .. } => None,
        // Qualified assoc-type refs (e.g. `Beam::Material`) cannot be resolved here;
        // resolution deferred to task ιₑ.
        reify_ast::TypeExprKind::QualifiedAssoc { .. } => None,
    }
}

/// Helper: resolve a TypeExpr to a DimensionVector (for dimensional algebra).
/// Returns None if the type cannot be resolved to a dimension.
///
/// For a `Named` type expr, checks builtins (`resolve_dimension_type`, which
/// scans `reify_core::NAMED_DIMENSIONS`) BEFORE the alias registry — the
/// dimension-algebra half of the builtin-before-alias precedence also
/// documented on `resolve_type_with_aliases` above. Regression oracle:
/// `tests::builtin_dimension_shadows_same_named_alias_in_dimension_resolution`
/// (task #5892).
///
/// `sigma` is the binding of the alias body being instantiated, or `None`
/// outside one. A `Named` operand it binds to `Type::Scalar { dimension }`
/// resolves to that dimension before anything else is consulted.
pub(crate) fn resolve_type_alias_expr_to_dimension(
    type_expr: &reify_ast::TypeExpr,
    alias_registry: &TypeAliasRegistry,
    sigma: Option<&HashMap<String, Type>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<DimensionVector> {
    match &type_expr.kind {
        // A function / arrow type `(T) -> U` (task 4595) has no dimension.
        reify_ast::TypeExprKind::Function { .. } => None,
        reify_ast::TypeExprKind::DimensionalOp { op, left, right } => {
            let left_dim =
                resolve_type_alias_expr_to_dimension(left, alias_registry, sigma, diagnostics)?;
            let right_dim =
                resolve_type_alias_expr_to_dimension(right, alias_registry, sigma, diagnostics)?;
            Some(if matches!(op, reify_ast::DimOp::Mul) {
                left_dim.mul(&right_dim)
            } else {
                left_dim.div(&right_dim)
            })
        }
        reify_ast::TypeExprKind::Named { name, .. } => {
            // An alias param bound to a dimension (`Q := Length`).
            if let Some(Type::Scalar { dimension }) = sigma.and_then(|s| s.get(name.as_str())) {
                return Some(*dimension);
            }
            // Try resolve_dimension_type for known dimension names
            // Use a temporary diagnostics vec to avoid polluting the main one
            let mut tmp_diags = Vec::new();
            if let Some(dim) = resolve_dimension_type(type_expr, &mut tmp_diags) {
                return Some(dim);
            }
            // Check alias registry: if the alias resolves to Scalar{dim}, use that dimension
            if let Some(entry) = alias_registry.lookup(name)
                && let Some(Type::Scalar { dimension }) = &entry.resolved_type
            {
                return Some(*dimension);
            }
            // Fall through to error
            diagnostics.push(
                Diagnostic::error(format!(
                    "cannot resolve '{}' to a dimension type in alias expression",
                    name
                ))
                .with_label(DiagnosticLabel::new(type_expr.span, "not a dimension type")),
            );
            None
        }
        reify_ast::TypeExprKind::IntegerLiteral(n) => {
            diagnostics.push(
                Diagnostic::error(format!(
                    "integer literal `{}` cannot appear as a dimension type",
                    n
                ))
                .with_label(DiagnosticLabel::new(
                    type_expr.span,
                    "expected a dimension name",
                )),
            );
            None
        }
        // Auto type-args cannot be resolved to a dimension;
        // `auto:` is resolved only at sub-component call-sites (auto_type_param_phase.rs).
        reify_ast::TypeExprKind::Auto { .. } => None,
        // Qualified assoc-type refs cannot be resolved to a dimension here;
        // resolution deferred to task ιₑ.
        reify_ast::TypeExprKind::QualifiedAssoc { .. } => None,
    }
}

/// Whether `name<type_args>` is a bare name in the module's enum shadow set:
/// the membership half of step 4 of [`resolve_entity_name_with_shadowing`],
/// whose doc says why each conjunct exists.
fn names_shadowing_enum(
    name: &str,
    type_args: &[reify_ast::TypeExpr],
    rctx: &ResolutionCtx,
) -> bool {
    type_args.is_empty() && rctx.is_shadowing_enum_name(name)
}

/// Resolve a type NAME against all four entity namespaces, applying the
/// enum shadowing precedence.
///
/// The single definition of "what does this name denote here?", shared by the
/// direct spelling (`resolve_type_expr`) and by a
/// parametric alias BODY (`resolve_type_alias_expr_with_subst`). That sharing
/// is the point, not an incidental refactor: #6259 recorded the decision that
/// alias bodies get NO separate name-resolution rule — a body resolves through
/// the identical path the direct spelling takes, at the same use site,
/// including under shadowing. One function is how that decision stops being a
/// convention two call sites have to keep in sync. Pinned by
/// `parametric_alias_body_shadow_parity`.
///
/// "Identical path" is a claim about THIS function, not about the two callers
/// end to end: each keeps arms of its own below it, and the alias-body caller
/// has neither of the `resolve_type_expr` caller's two. The E_BARE_SCALAR guard is
/// deliberately absent. The DEFERRED non-parametric alias arm (#6259) is a real
/// parity GAP, not a deliberate exclusion: a body naming an entity INDIRECTLY,
/// through a non-parametric alias that is itself entity-bodied
/// (`resolved_type: None`), fails where the direct spelling succeeds —
/// `type Inner = Zq` + `type Outer<T> = Option<Inner>` used as `Outer<Real>`
/// reports `unresolved type: Outer<Real>` where direct `Option<Inner>` lowers
/// to `Option(Enum("Zq"))`. Loud rather than silently wrong, and not a
/// regression; pinned as a known gap by
/// `parametric_alias_deferred_alias_body_known_gap`.
///
/// That sharing covers APPLIED names (`N<Args>`) as well as bare ones, and
/// only since task #6477. The two applied arms used to sit in
/// `resolve_type_expr`, so the alias-body caller silently
/// lacked them and `type W<U> = Box2<U>` dropped its argument at every use
/// site — precisely the silent drop arm 1 exists to prevent, reintroduced by
/// the arm's PLACEMENT. They live here now, which is what makes the paragraph
/// above structurally true rather than aspirational. Pinned by the applied
/// rows of `parametric_alias_entity_body_use_site`.
///
/// The two callers differ in exactly one thing: how a type ARGUMENT recurses.
/// That is `resolve_arg` — the direct spelling recurses through
/// `resolve_type_expr` with the use site's parameter
/// scope; an alias body recurses through `resolve_type_alias_expr_with_subst`
/// with its `subst`, so the alias's own params stay bound inside its arguments
/// and nothing ambient leaks in.
///
/// Order, and why each step is where it is:
///
/// 1. Structure-with-args — `N<Args>` where N is a structure or occurrence def
///    becomes `Type::Applied`, so the arguments survive into the bound walk
///    instead of being dropped (task 4603 γ). The arguments are bound by
///    `type_args::bind_type_args`: padded with the trailing defaults, or one
///    coded arity error and `Type::Error` (task 9358 α₁).
///
/// 2. Trait-with-args — `N<Args>` where N is a trait is rejected outright with
///    E_TYPE_ARG_ON_TRAIT (task 5049 α). AFTER step 1, so a name that is both
///    a structure and a trait resolves as the structure.
///
/// 2b. Enum-with-args — `N<Args>` where N is an enum in the constructor table
///    is bound like step 1's structure: the padded `Type::Applied`, or one coded
///    arity error and `Type::Error` (#8214, task 9358 α₁). AFTER steps 1-2, so
///    a structure or trait of the same name keeps its arm (#11977).
///
/// 3a. A type parameter, a non-parametric alias or a builtin given type
///    arguments is one coded arity error and `Type::Error` (task 9358 α₁).
///
/// 3. `resolve_type_with_aliases` — builtins, type params, resolved
///    NON-parametric aliases, structures, traits. A parametric alias's entry is
///    hidden here, so the `resolve_type_expr` caller's parametric-alias arm
///    instantiates every use of one, even when the alias DFS resolved its body
///    whole.
///
/// 4. Shadowing-enum override (task #5429; PRD
///    docs/prds/v0_6/uniform-member-access.md §4 M5 / D8): a user enum
///    (local or imported) `enum N` outranks a same-named lower-tier
///    `structure def N` (the rule: `name_env::enums_shadowing_templates`), so
///    `enum Fit` +
///    `param fit : Fit` lowers to `Type::Enum("Fit")` rather than being
///    conflated with std.tolerancing's `structure def Fit`. A bare GENERIC
///    shadowing enum goes through `resolve_argless_enum_annotation` when the
///    context's enum fallback holds it, exactly as in step 5.
///
///    Each conjunct earns its place:
///
///    - `type_args.is_empty()` — bare names only, the same gate step 5 uses.
///      An applied `N<Args>` never reaches here: steps 1-3a decide every
///      applied name a namespace knows. Regression oracle:
///      `tests::applied_form_is_not_shadowed`.
///    - `matches!(ty, Type::StructureRef(_))` — only the structure arm is
///      overridable. Builtins, type params and aliases return EARLIER inside
///      `resolve_type_with_aliases`, so their precedence is preserved for
///      free (a local `enum Length` cannot shadow the builtin LENGTH
///      dimension); trait objects are deliberately left alone
///      (local-enum-vs-prelude-TRAIT collisions are out of #5429's scope).
///    - set membership — a context built without a shadow has an empty one,
///      so the override is inert there.
///
/// 5. Enum-name fallback (task 2998): an enum used as an inner type arg of a
///    parameterized builtin (e.g. the `QoIDescriptor` in
///    `Option<QoIDescriptor>`) reaches here because step 1 resolves builtins /
///    aliases / structures / traits but NOT enums. Consult the context's enum
///    fallback (see [`ResolutionCtx::with_enum_fallback`] for where it is
///    present; absent otherwise). A bare
///    GENERIC enum goes through `resolve_argless_enum_annotation`: defaults
///    fill it, or it is the coded arity error and `Type::Error`. Bare names
///    only: an `Enum<Args>` form was decided by step 2b. Only a context that
///    carries the fallback resolves a bare enum here; the enum-variant-payload
///    path (enums_phase.rs) has none and binds a bare enum itself through
///    `resolve_argless_enum_annotation`.
///
/// `None` means the name is unknown in every namespace — in APPLIED position
/// as well as bare, since steps 1-3a decide those here now; no caller-level
/// enum arm keys on that `None` any more (task 9358 α₁). Beyond
/// that, the `resolve_type_expr` caller keeps two arms of its own below this function —
/// the deferred non-parametric alias body, the E_BARE_SCALAR guard — which the
/// alias-body caller does NOT have; see the parity note above for which of the
/// two absences is deliberate and which is a known gap. Both callers emit their
/// own `unresolved type` diagnostic.
fn resolve_entity_name_with_shadowing(
    name: &str,
    type_args: &[reify_ast::TypeExpr],
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
    resolve_arg: &mut dyn FnMut(&reify_ast::TypeExpr, &mut Vec<Diagnostic>) -> Option<Type>,
) -> Option<Type> {
    // Step 1 — structure-with-args arm (task 4603 γ — un-drop fix; padded and
    // checked since task 9358 α₁).
    //
    // When `name` is a structure in the constructor table AND `type_args` is
    // non-empty, the caller is writing something like `Coupling<Prismatic>`.
    // The simple-name step below (`resolve_type_with_aliases`) would produce
    // `Type::StructureRef("Coupling")` and **silently drop** the type args —
    // making `Coupling<Prismatic>` and `Coupling<Revolute>` identical. This arm
    // intercepts that case first.
    //
    // Each arg is resolved recursively through the caller-supplied `resolve_arg`
    // (the same recursion that `List<T>`, `Map<K,V>`, etc. use for their own
    // args). An arg that resolves to `None` becomes `Type::Error` (anti-cascade
    // sentinel — the diagnostic was already pushed). The args are then bound
    // against the structure's declared parameters by `type_args::bind_type_args`
    // (PRD docs/prds/v0_6/generic-instantiation-and-call-binding.md §6.1): a
    // count in range yields an `Applied` PADDED with the trailing defaults
    // (resolved for this use site, D2), so `Holder<Bolt>` and
    // `Holder<Bolt, Steel>` are one type (INV-α2); a count out of range is one
    // coded `E_TYPE_ARG_ARITY` error and `Type::Error`, so no caller adds
    // `unresolved type`. Empty `type_args` falls through to
    // `resolve_type_with_aliases` and becomes `Type::StructureRef`.
    if !type_args.is_empty()
        && let Some(entry) = rctx.ctors().structure(name)
    {
        let args: Vec<Type> = type_args
            .iter()
            .map(|arg_expr| resolve_arg(arg_expr, diagnostics).unwrap_or(Type::Error))
            .collect();
        let params = ctor_type_params(entry, rctx);
        let ctor = TypeCtor {
            kind: TypeCtorKind::Structure,
            name,
        };
        return Some(
            match bind_type_args(TypeArity::Declared(&params), args, ctor, span) {
                Ok(sigma) => Type::Applied {
                    name: name.to_string(),
                    args: sigma.args().to_vec(),
                },
                Err(diagnostic) => {
                    diagnostics.push(diagnostic);
                    Type::Error
                }
            },
        );
    }

    // Step 2 — trait-with-args rejection arm (task 5049 α — E_TYPE_ARG_ON_TRAIT).
    //
    // When `name ∈ trait_names` AND `type_args` is non-empty, the caller is
    // writing something like `SpecLike<Foo>`. Unlike the structure-with-args
    // arm above, trait type-arguments are not yet a supported language
    // feature: the simple-name step below (`resolve_type_with_aliases`)
    // would produce bare `Type::TraitObject("SpecLike")` and **silently drop**
    // the type args, with no diagnostic and no arity/bound check. This arm
    // intercepts that case first and rejects it outright.
    //
    // Placed AFTER the structure arm so a name that is both a structure and a
    // trait with args still resolves via `Type::Applied` (structure wins over
    // trait — the same precedence `resolve_type_with_aliases` uses for the
    // bare-name case). This is a real, constructible branch, not
    // just defensive ordering: nothing in the unified entity namespace stops
    // a `structure def` and a `trait` from sharing a name (`Declaration::Trait`
    // is never run through `record_or_report_duplicate` in
    // `pre_pass::collect_decl_refs`, unlike `Structure`/`Field`/`Occurrence`/
    // `Constraint`), so `resolution_trait_names` and `resolution_ctors`
    // (built independently in `names_phase::build_resolution_names`) can both
    // contain the same name. Verified by the integration test
    // `name_shared_by_structure_and_trait_prefers_structure_applied_path` in
    // crates/reify-compiler/tests/harness_traits/trait_type_arg_rejection_tests.rs. Placed
    // BEFORE simple-name resolution so the rejection fires regardless of any
    // same-name shadow later in the fallthrough.
    //
    // Returns Some(Type::Error) (poison sentinel) + one TypeArgOnTrait
    // diagnostic, suppressing the generic UnresolvedType cascade so the user
    // sees exactly one clean E_TYPE_ARG_ON_TRAIT error (mirrors the
    // BareScalarType anti-cascade pattern in `resolve_type_expr`).
    //
    // Deferred alternative (NOT implemented here): extending `Type::Applied`
    // to traits with their own bound/arity checking, i.e. treating a
    // type-arg-applied trait object as a first-class generic type rather than
    // flatly rejecting it. Tracked as task #5024 (generic-trait type-args
    // language design PRD bookmark) — deliberately out of scope until that
    // PRD is authored.
    //
    // Invariant: non-empty `type_args` + `trait_names` hit (and not already a
    // structure) ⇒ Type::Error + TypeArgOnTrait, built by the one arity rule
    // (`type_args::check_type_arity`, D3); empty `type_args` falls
    // through to `resolve_type_with_aliases` and becomes `Type::TraitObject`
    // (unchanged).
    if rctx.traits.contains(name) && !type_args.is_empty() {
        let ctor = TypeCtor {
            kind: TypeCtorKind::Trait,
            name,
        };
        if let Err(diagnostic) = check_type_arity(&TypeArity::Fixed(0), type_args.len(), ctor, span)
        {
            diagnostics.push(diagnostic);
        }
        return Some(Type::Error);
    }

    // Step 2b — applied-enum arm (#8214, task 9358 α₁).
    //
    // When `name` is an enum in the constructor table AND `type_args` is
    // non-empty (`Ge<Real>`, `Result<T, E>`), the arguments are resolved
    // through `resolve_arg` exactly as step 1 resolves a structure's, and bound
    // against the enum's declared parameters by `type_args::bind_type_args`: a
    // count in range is the `Applied` padded with the trailing defaults, a
    // count out of range (including any argument to a non-generic enum) is one
    // coded `E_TYPE_ARG_ARITY` error and `Type::Error`. Living HERE is what
    // gives an applied enum every position the shared resolver reaches —
    // nested in a builtin, in an alias body, in a constraint-def param — where
    // it used to be a caller-level fallback a few positions ran.
    //
    // AFTER steps 1 and 2, so an applied name that is also a structure or a
    // trait keeps their arms: a local generic `enum Fit<T>` shadowing the
    // prelude `structure def Fit`, written `Fit<Length>`, is still the
    // structure arity error (the defect #11977 owns). BEFORE step 3a, so an
    // applied enum is never classified as a builtin given arguments.
    if !type_args.is_empty()
        && let Some(entry) = rctx.ctors().enum_(name)
    {
        let args: Vec<Type> = type_args
            .iter()
            .map(|arg_expr| resolve_arg(arg_expr, diagnostics).unwrap_or(Type::Error))
            .collect();
        let params = ctor_type_params(entry, rctx);
        return Some(bind_enum_annotation(name, &params, args, diagnostics, span));
    }

    // Step 3a — a bare name given type arguments (task 9358 α₁, #7337, R9): a
    // type parameter, a NON-parametric alias (resolved or entity-bodied) or
    // anything else `resolve_type_with_aliases` resolves (a builtin such as
    // `Int`, `Length` or `Orientation`) takes no type arguments, so the written
    // ones are one coded arity error, not silently dropped. A parametric alias
    // falls through to step 3, while an unknown applied name returns `None`
    // here, leaving each caller's own unresolved handling to report it. In the
    // `resolve_type_expr` caller a parametric alias reaching here is
    // instantiated by that caller's parametric-alias arm, since step 3 below
    // hides its entry. That includes one whose body the alias DFS resolved
    // whole because the body names no parameter (`type Gq<T> = List<Length>`).
    // The alias-body caller (`resolve_type_alias_expr_with_subst`) binds an
    // applied parametric alias in its own arm before calling this helper, so
    // none reaches here from it.
    //
    // The one alias lookup serves this step and step 3.
    let alias = rctx.aliases.lookup(name);
    if !type_args.is_empty() {
        let kind = if rctx.type_params.contains(name) {
            Some(TypeCtorKind::TypeParam)
        } else if let Some(entry) = alias {
            entry.type_params.is_empty().then_some(TypeCtorKind::Alias)
        } else if resolve_type_with_aliases(name, rctx).is_some() {
            Some(TypeCtorKind::Builtin)
        } else {
            // Unknown in every namespace: step 3 would repeat this lookup in the
            // same context, and the bare-enum fallback skips an applied name.
            return None;
        };
        if let Some(kind) = kind {
            let ctor = TypeCtor { kind, name };
            if let Err(diagnostic) =
                check_type_arity(&TypeArity::Fixed(0), type_args.len(), ctor, span)
            {
                diagnostics.push(diagnostic);
            }
            return Some(Type::Error);
        }
    }

    // Step 3 — builtins, type params, NON-parametric aliases, structures,
    // traits. A parametric alias's entry is hidden from this simple-name step:
    // the name resolves in a context with no aliases, so a type parameter,
    // structure or builtin of the same name still wins, and otherwise the name
    // falls through. In the `resolve_type_expr` caller its parametric-alias arm
    // then instantiates the use, deciding both its count and its bare form. In
    // the alias-body caller an applied parametric alias was already bound by
    // that caller's own arm, and a bare one falls through to `None`, just as a
    // bare alias whose body names its parameter does.
    let simple = match alias {
        Some(entry) if !entry.type_params.is_empty() => {
            resolve_type_with_aliases(name, &rctx.with_aliases(&NO_ALIASES))
        }
        _ => resolve_type_with_aliases(name, rctx),
    };
    if let Some(ty) = simple {
        if matches!(ty, Type::StructureRef(_)) && names_shadowing_enum(name, type_args, rctx) {
            return Some(
                resolve_fallback_bare_enum(name, rctx, diagnostics, span)
                    .unwrap_or_else(|| Type::Enum(name.to_string())),
            );
        }
        return Some(ty);
    }

    if type_args.is_empty()
        && let Some(ty) = resolve_fallback_bare_enum(name, rctx, diagnostics, span)
    {
        return Some(ty);
    }

    None
}

/// Does `name` denote a type here at all?
///
/// The name-existence half of [`resolve_entity_name_with_shadowing`], for
/// callers that need the verdict without the `Type` —
/// [`validate_pub_parametric_alias_def_site`] being the one today.
///
/// Defined BY that resolver rather than beside it, and that is the point: task
/// #6477 exists because the def-site guard's own hand-written disjunction and
/// the resolver's namespace list DRIFTED — the guard had no enum arm while the
/// resolver had its enum fallback — so an alias body naming a plainly
/// declared `enum` was rejected at its own definition site. Asking the resolver
/// makes the next namespace a single-site addition instead of two copies that
/// must be kept in step by hand.
///
/// Enums answer through the context's enum fallback, so a caller that cares
/// about them must derive one ([`ResolutionCtx::with_enum_fallback`]) — the same
/// channel the `resolve_type_expr` and alias-body tails read, rather than a second
/// plumbing axis for the same question.
///
/// Two disjuncts stay OUTSIDE the resolver, neither of them drift:
///
/// - `is_parameterized_builtin_name` — `Vector3`, `Keyed`, `Option`, … are
///   never written bare, so they have no `resolve_type_name` entry and the
///   bare-name resolver cannot see them. `pub type Vec3<Q: Dimension> =
///   Vector3<Q>` needs this arm. The predicate reads the same table rows
///   (`PARAMETERIZED_BUILTIN_TYPES`) the resolver resolves, so the two cannot
///   name different builtins.
/// - an alias entry with `resolved_type: None` — DELIBERATELY more permissive
///   than the resolver's alias arm, which matches only a resolved entry. An
///   entity-bodied non-parametric alias (`type Inner = Zq`) carries exactly
///   that shape until its use site re-resolves it (task #6259), so a def site
///   that rejected it would be a false positive on a name that does exist.
fn type_name_is_known(name: &str, rctx: &ResolutionCtx) -> bool {
    if is_parameterized_builtin_name(name) || rctx.aliases.lookup(name).is_some() {
        return true;
    }
    // A bare generic enum's arity diagnostic is irrelevant to whether the name
    // exists, so it is dropped. No parameter is in scope: the question is about
    // the module's names.
    resolve_entity_name_with_shadowing(
        name,
        &[],
        &rctx.without_params(),
        &mut Vec::new(),
        SourceSpan::empty(0),
        &mut |_, _| None,
    )
    .is_some()
}

/// Resolve a full TypeExpr at a use site, handling parameterized aliases.
///
/// Falls through: builtins → type params → non-parameterized aliases →
/// parameterized aliases → trait names.
/// Returns None if the type cannot be resolved (caller handles "unresolved" error).
///
/// The dimension-kinded type parameters in `rctx` (params declared with
/// `Q: Dimension`; empty unless the caller derived them in) are threaded into
/// [`resolve_parameterized_builtin_type`], whose dimension slot
/// (`Scalar<Q>`, `Vector3<Q>`, `Point3<Q>`) detects a dimension param and
/// returns `Type::ScalarParam(Q)` / `Type::vec3(ScalarParam(Q))` /
/// `Type::point3(ScalarParam(Q))` instead of routing to
/// `resolve_type_alias_expr_to_dimension`. The same classification applies
/// when such a param reaches the slot through a parametric alias
/// (`resolve_parameterized_alias`).
pub(crate) fn resolve_type_expr(
    type_expr: &reify_ast::TypeExpr,
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    let (name, type_args) = match &type_expr.kind {
        reify_ast::TypeExprKind::Named { name, type_args } => (name.as_str(), type_args.as_slice()),
        // Arrow / function type `(T) -> U` (task 4595): recursively resolve each
        // param + the return via this same resolver (threading the type and
        // dimension parameters in scope through), so `T`/`U` inside the arrow
        // resolve to `Type::TypeParam`. Returns `Type::Function`, which the
        // existing generic-fn resolver path (unify → substitute_type_params)
        // consumes to type-check a lambda argument against a `(T)->U` parameter.
        // Returns None if any sub-part is unresolved so the caller emits a single
        // "unresolved type" diagnostic for the whole arrow type.
        reify_ast::TypeExprKind::Function {
            params,
            return_type,
        } => {
            let mut resolved_params = Vec::with_capacity(params.len());
            for p in params {
                resolved_params.push(resolve_type_expr(p, rctx, diagnostics)?);
            }
            let resolved_return = resolve_type_expr(return_type, rctx, diagnostics)?;
            return Some(Type::Function {
                params: resolved_params,
                return_type: Box::new(resolved_return),
            });
        }
        reify_ast::TypeExprKind::DimensionalOp { .. } => return None,
        reify_ast::TypeExprKind::IntegerLiteral(n) => {
            diagnostics.push(
                Diagnostic::error(format!(
                    "integer literal `{}` is only allowed as a type argument of `Tensor` or `Matrix`",
                    n
                ))
                .with_label(DiagnosticLabel::new(type_expr.span, "integer literal not allowed in this position")),
            );
            return None;
        }
        // Auto type-args cannot be resolved to a concrete type here;
        // `auto:` is resolved only at sub-component call-sites (auto_type_param_phase.rs).
        reify_ast::TypeExprKind::Auto { .. } => return None,
        // Qualified assoc-type refs cannot be resolved here;
        // resolution deferred to task ιₑ.
        reify_ast::TypeExprKind::QualifiedAssoc { .. } => return None,
    };
    // Check parameterized builtins (List<T>, Set<T>, Map<K,V>, Option<T>)
    if !type_args.is_empty()
        && let Some(ty) = resolve_parameterized_builtin_type(
            name,
            type_args,
            rctx,
            None,
            diagnostics,
            type_expr.span,
        )
    {
        return Some(ty);
    }

    // Bare dimension-kinded param intercept (task ε, kind-misuse case #2).
    //
    // A dimension-kinded type parameter (Q ∈ rctx's dim params) may ONLY appear
    // in a dimension slot (Scalar<Q>, Vector3<Q>, Point3<Q>); using it as a
    // bare ordinary type — e.g. `fn k<Q: Dimension>(x: Q)` — is a kind error.
    // Intercept BEFORE resolve_type_with_aliases so we do NOT return
    // Type::TypeParam("Q") (which would be silently wrong); emit a single
    // DimParamKind Error + return Some(Type::Error) (anti-cascade poison).
    //
    // Guard: type_args is empty (bare name) and name is a dim param in `rctx`.
    // Non-bare usages (Q<…>) fall through to the concrete path as before.
    // A context with no dimension-kinded param (every one not derived with
    // them) never takes this arm.
    if type_args.is_empty() && rctx.dim_params.contains(name) {
        diagnostics.push(
            Diagnostic::error(format!(
                "dimension-kinded type parameter '{}' used as an ordinary type; \
                 it may only appear in a dimension slot, e.g. `Scalar<{}>`, `Vector3<{}>`, \
                 or `Point3<{}>`",
                name, name, name, name
            ))
            .with_code(DiagnosticCode::DimParamKind)
            .with_label(DiagnosticLabel::new(
                type_expr.span,
                "dimension-kinded parameter cannot be used as an ordinary type",
            )),
        );
        return Some(Type::Error);
    }

    // Name resolution across all four namespaces — applied forms included,
    // then the bare-name steps with the enum shadowing precedence.
    // Shared with the parametric alias-body path so an alias body and the
    // direct spelling cannot drift (see the helper's doc).
    //
    // `resolve_arg` is the only thing the two callers differ in: here, each
    // type argument recurses through this same resolver, so the use
    // site's type/dim parameter scope and namespaces apply to it.
    if let Some(ty) = resolve_entity_name_with_shadowing(
        name,
        type_args,
        rctx,
        diagnostics,
        type_expr.span,
        &mut |arg_expr, arg_diagnostics| resolve_type_expr(arg_expr, rctx, arg_diagnostics),
    ) {
        return Some(ty);
    }

    // Deferred non-parametric alias body (task 6259): `type AL = <Body>` whose
    // body names an ENTITY — an enum, a structure def, an occurrence def or a
    // trait — cannot be resolved by the alias DFS, which runs in
    // `phase_aliases` BEFORE the structure/trait/enum name sets exist. The DFS
    // therefore leaves such an entry with `resolved_type: None`, and
    // `resolve_type_with_aliases` above skips it (its alias arm requires
    // `resolved_type`), so the name used to fall all the way through to the
    // caller's hard `unresolved type: AL`.
    //
    // Resolve it HERE instead, at the use site, where all four namespaces are
    // finally in scope: `structure_names` / `trait_names` as arguments, enums
    // via the context's enum fallback just above. This is the
    // same deferral the parametric-alias path already performs — and it needs
    // no producer-side change, because `resolve_alias_dfs` stores
    // `type_expr: Some(..)` unconditionally for EVERY alias, parametric or not.
    //
    // Placement: after the enum fallback (so a same-named enum still
    // wins, matching `resolve_type_with_aliases`'s builtin-before-alias
    // precedence) and before the E_BARE_SCALAR guard (so `type S = Scalar<Q>`
    // used as `S` resolves rather than tripping the bare-`Scalar` error).
    //
    // Three non-obvious requirements, each pinned by a regression lock in
    // `tests/harness_langcore/type_alias_compile_tests.rs`:
    //
    //   * The alias stack check (`alias_frame`) is MANDATORY, not defensive.
    //     `type C1 = C2` / `type C2 = C1` leaves both entries in exactly this
    //     shape, so without it this recurses until the stack overflows. On
    //     `None` (cycle) we fall through, preserving the existing `circular
    //     type alias` + `unresolved type` output. It needs no depth cap: each
    //     nested level enters a distinct entry from the finite set reachable
    //     through the caller's registry and the `body_scope` registries built
    //     at seed time, and the stack rejects repeats.
    //
    //   * Inner diagnostics go to a SCRATCH vector and are committed only on
    //     success. The definition-site DFS already reported an unresolvable
    //     body (e.g. `type Bad = Scalar<NotADim>`, pinned by
    //     `alias_dfs_diagnostic_tests.rs`); re-resolving that body at every use
    //     site with the caller's real vector would duplicate the error once per
    //     use. Same commit-on-success / discard-on-failure discipline as
    //     `resolve_type_alias_expr`'s `tmp_diags`.
    //
    //   * The recursion runs in an EMPTY type/dim parameter scope, NOT the
    //     caller's. `reify-ast/src/decl.rs:36` documents `Declaration` as "A
    //     top-level declaration in a module" and `Declaration::TypeAlias` is
    //     one of its variants — there is no nested-scope alias form anywhere in
    //     the AST, so a type alias is ALWAYS declared where no type or
    //     dimension parameter is in scope. Combined with the
    //     `type_params.is_empty()` guard below, the body of a NON-parametric
    //     alias can never legitimately name one. An empty set is therefore not
    //     merely the safer choice — it IS the alias's own declaration-site
    //     scope, i.e. the correct one. Threading the use site's scope in is
    //     capture, never a feature: it made `type AL = T` used inside
    //     `structure def D<T>` lower to `Type::TypeParam("T")` with no
    //     diagnostic at all, and made `type AD = Q` used in
    //     `fn k<Q: Dimension>(..)` report `Q`, a name the alias's declaration
    //     scope never had. Do not "restore" the caller's scope believing it
    //     usefully threads context through.
    //
    //   * The body's ALIAS names resolve in the entry's `body_registry`, the
    //     scope its defining module captured on export, not in the caller's
    //     registry (#10354). Otherwise an importer's own alias named like one
    //     the body mentions, or like the entity it names, captures it. Its
    //     ENTITY names still resolve here, at the use site. Pinned by
    //     `tests/harness_result_annotation/user_module_alias_import_tests.rs`.
    if type_args.is_empty()
        && let Some(alias_entry) = rctx.aliases.lookup(name)
        && alias_entry.resolved_type.is_none()
        && alias_entry.type_params.is_empty()
        && let Some(body) = alias_entry.type_expr.as_ref()
        && let Some(frame) = rctx.alias_frame(alias_entry)
    {
        let mut tmp_diags = Vec::new();
        // The alias's own declaration scope — a top-level decl has neither a
        // type nor a dimension parameter in scope (see the third bullet above).
        let body_ctx = rctx
            .entering(&frame)
            .with_aliases(alias_entry.body_registry(rctx.aliases))
            .without_params();
        if let Some(ty) = resolve_type_expr(body, &body_ctx, &mut tmp_diags) {
            // Success: surface any diagnostics the body legitimately produced
            // on the way to resolving (the def-site DFS could not have emitted
            // these — it failed before reaching them).
            diagnostics.extend(tmp_diags);
            return Some(ty);
        }
        // Failure: DISCARD tmp_diags. The definition site already reported this
        // body; the caller's `unresolved type: AL` remains the use-site error.
    }

    // E_BARE_SCALAR guard: bare `Scalar` (no type arg) is not a valid type.
    //
    // Fires ONLY when name == "Scalar" AND type_args is empty — which means:
    //   • The parameterised-builtin check above did NOT fire (type_args was empty).
    //   • The simple-name block above did NOT resolve it (Scalar has no default in
    //     resolve_type_name since task 4375 γ removed the `Type::length()` arm).
    //   • No user-defined alias named "Scalar" is in scope (that would have matched).
    //
    // Guard placement rationale: fires after builtins/type-params/aliases/structures/traits
    // have all failed, so a user alias named "Scalar" still wins.  The `type_args.is_empty()`
    // condition keeps `Scalar<BadDim>` routing to the parameterised-builtin path where it
    // surfaces the precise dimension error (task 4375 γ design decision D2).
    //
    // Returns Some(Type::Error) (poison sentinel) + one BareScalarType diagnostic,
    // suppressing the generic UnresolvedType cascade so the user sees exactly one clean
    // E_BARE_SCALAR error (mirrors the DimParamKind anti-cascade pattern at line 1341).
    if name == "Scalar" && type_args.is_empty() {
        diagnostics.push(
            Diagnostic::error(
                "bare `Scalar` is not a valid type: write `Scalar<Q>` or a named dimension \
                 like `Length`",
            )
            .with_code(DiagnosticCode::BareScalarType)
            .with_label(DiagnosticLabel::new(type_expr.span, "bare `Scalar` type")),
        );
        return Some(Type::Error);
    }

    // Check parameterized alias instantiation
    if let Some(alias_entry) = rctx.aliases.lookup(name)
        && !alias_entry.type_params.is_empty()
    {
        return resolve_parameterized_alias(
            alias_entry,
            type_args,
            rctx,
            diagnostics,
            0,
            type_expr.span,
        );
    }

    None
}

/// Walk a chain of UNRESOLVED, NON-PARAMETRIC type aliases to the name their
/// bodies ultimately spell, e.g. `A2 = A1` / `A1 = Zq` yields `Some("Zq")`
/// (task 6259).
///
/// # Why this exists — three positions that own a PRIVATE enum namespace
///
/// The deferred use-site arm in [`resolve_type_expr`]
/// resolves an entity-bodied alias by RECURSING into that same function, so the
/// body's ENUM-ness is only visible where the context carries an enum fallback
/// (see [`ResolutionCtx::with_enum_fallback`] for where that is).
///
/// ONE declared-type position carries no such fallback (task 6259 described
/// three; 6416 gave the constraint-def one a fallback, and 12211 the trait-member
/// one): `compile_builder/enums_phase.rs`, the enum variant payload field. It owns
/// a PRIVATE enum namespace, consulted by a post-hoc fallback AFTER
/// `resolve_type_expr` has already returned `None`, and keyed on
/// the OUTER name — which for `type AL = Zq` is `AL`, never `Zq`. The body's
/// enum-ness is therefore structurally unreachable there.
///
/// That site resolves its private namespace against
/// `unresolved_alias_body_name(name, reg).unwrap_or_else(|| name.to_string())`,
/// so the lookup sees `Zq` and matches the direct spelling exactly.
///
/// # Why NOT derive an enum fallback at the remaining site instead
///
/// That uniform-looking alternative perturbs the DIRECT path. Whether the
/// perturbation is WANTED is a per-site judgement, and the constraint-def site
/// is the worked example of it being wanted: this doc previously argued the
/// change there was out of scope because it "would make that same direct
/// spelling start storing `Some(Type::Enum("Zq"))`, changing what
/// `expand_constraint_inst` type-checks at every instantiation site". That is
/// exactly what task 6416 then did ON PURPOSE — the check (task 4546) skips
/// params whose `ty` is `None`, so it had been silently inert for every
/// enum-typed constraint param, which was the defect. MEASURED after 6416:
/// `param g : Zq` and `param g : AL` both store `Some(Enum("Zq"))` with zero
/// diagnostics, and an `Int` arg at the instantiation site now raises exactly
/// one `ConstraintArgTypeMismatch` through both spellings.
///
/// So: do not read the paragraph above as a blanket prohibition. Before deriving
/// a fallback at `enums_phase.rs`, work out what the DIRECT path at
/// that site would start storing and who consumes it; the constraint-def
/// precedent says a deliberate, tested change of that consumer is legitimate,
/// while an incidental one is not.
///
/// This helper is still load-bearing at all three of its call sites, INCLUDING
/// the constraint-def and trait-member ones where a fallback is now derived,
/// because the enum fallback is gated on `type_args.is_empty()` while this hop
/// is not. MEASURED at `defs_phase.rs` after 6416: with the hop removed, `param g : AL<Int>`
/// starts emitting a spurious "unknown type 'AL'", while the bare `param g : AL`
/// stays clean via the enum fallback. Its remaining reach there is therefore
/// exactly the PARAMETERISED alias form. Do not delete it as newly redundant.
///
/// # Contract
///
/// * Walks only entries with `resolved_type.is_none() && type_params.is_empty()`
///   — a RESOLVED alias needs no hop (`resolve_type_with_aliases` already
///   handled it) and a PARAMETRIC one belongs to `resolve_parameterized_alias`.
/// * Follows only a bare `Named { type_args: [] }` body. A non-bare body
///   (`type A = Option<Zq>`, a `DimensionalOp`, …) yields `None`, leaving those
///   cases at today's behaviour — which is also what the DIRECT spelling does
///   there, so parity still holds (pinned by the direct-baseline assertions in
///   `alias_to_entity_type_private_enum_namespaces`).
/// * Each hop looks the next name up in the hopped entry's
///   [`TypeAliasEntry::body_registry`], the scope that defined the alias it
///   leaves, so an importer's own alias cannot capture a link of an imported
///   chain (#10354).
/// * Carries a `visited` set so `type C1 = C2` / `type C2 = C1` terminates
///   instead of looping. This is the SAME cycle hazard the context's alias
///   stack ([`ResolutionCtx::alias_frame`]) guards for the deferred arm, in a
///   second place — mandatory, not defensive: a circular alias leaves BOTH
///   entries in exactly the shape this walk follows. It is keyed on
///   [`AliasEntryId`] rather than the name, for the same false-cycle reason
///   (#10354). This walk is a plain loop with no re-entrancy into the
///   resolver, so a local `HashSet` suffices.
/// * Returns the TERMINAL name — the first body name that is not itself an
///   unresolved non-parametric alias. The caller resolves it against its own,
///   use-site entity namespace. That name may still be unknown there, in which
///   case the caller's existing unresolved handling runs unchanged.
pub(crate) fn unresolved_alias_body_name(name: &str, reg: &TypeAliasRegistry) -> Option<String> {
    let mut visited: HashSet<AliasEntryId> = HashSet::new();
    let mut scope = reg;
    let mut current = name;
    let mut hopped: Option<&str> = None;

    while let Some(entry) = scope.lookup(current) {
        if !visited.insert(entry.identity()) {
            // Cycle (`type C1 = C2` / `type C2 = C1`): the chain has no terminal
            // body name, so yield `None`. The caller then keeps its raw name and
            // runs its existing unresolved handling, which leaves the
            // definition-site `circular type alias` diagnostic as the only report.
            return None;
        }
        if entry.resolved_type.is_some() || !entry.type_params.is_empty() {
            break;
        }
        let Some(body) = entry.type_expr.as_ref() else {
            break;
        };
        let reify_ast::TypeExprKind::Named {
            name: body_name,
            type_args,
        } = &body.kind
        else {
            return None;
        };
        if !type_args.is_empty() {
            return None;
        }
        hopped = Some(body_name.as_str());
        current = body_name.as_str();
        scope = entry.body_registry(scope);
    }

    hopped.map(str::to_string)
}

/// Maximum recursion depth for parameterized alias instantiation.
/// Prevents stack overflow from recursive type aliases like `type A<T> = List<A<T>>`.
const MAX_ALIAS_INSTANTIATION_DEPTH: usize = 64;

/// Instantiate a parameterized alias by substituting type arguments.
///
/// Builds a substitution map from param names to concrete types, then
/// resolves the alias body with those substitutions applied.
///
/// `rctx` is what the type arguments and the body's entity names resolve
/// against, and `use_span` is where the caller is written; it is forwarded
/// unchanged into the body, so every diagnostic the body raises lands at an
/// offset in the caller's own source. See
/// [`resolve_type_alias_expr_with_subst`].
pub(crate) fn resolve_parameterized_alias(
    alias_entry: &TypeAliasEntry,
    type_args: &[reify_ast::TypeExpr],
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
    depth: usize,
    use_span: SourceSpan,
) -> Option<Type> {
    if depth > MAX_ALIAS_INSTANTIATION_DEPTH {
        diagnostics.push(
            Diagnostic::error(format!(
                "type alias '{}' exceeds maximum instantiation depth (recursive type alias)",
                alias_entry.name
            ))
            .with_label(DiagnosticLabel::new(
                alias_entry.span,
                "recursive expansion",
            )),
        );
        return None;
    }
    // Resolve each written type argument to a concrete Type, then bind them
    // through the one binder (PRD
    // docs/prds/v0_6/generic-instantiation-and-call-binding.md §6.1): it checks
    // the count and fills the trailing defaults. The arguments resolve in the
    // caller's scope, with none of its type parameters dimension-kinded.
    let arg_ctx = rctx.without_dim_params();
    let mut args: Vec<Type> = Vec::with_capacity(type_args.len());
    for arg_expr in type_args {
        let resolved = resolve_type_expr(arg_expr, &arg_ctx, diagnostics);
        if let Some(ty) = resolved {
            args.push(ty);
        } else {
            diagnostics.push(
                Diagnostic::error(format!(
                    "unresolved type argument '{}' for alias '{}'",
                    arg_expr, alias_entry.name
                ))
                .with_code(DiagnosticCode::UnresolvedType)
                .with_label(DiagnosticLabel::new(arg_expr.span, "unknown type")),
            );
            return None;
        }
    }
    let ctor = TypeCtor {
        kind: TypeCtorKind::Alias,
        name: &alias_entry.name,
    };
    // An arity error is the whole verdict: `Type::Error`, so the caller adds no
    // `unresolved type`.
    let subst = match bind_type_args(
        TypeArity::Declared(&alias_entry.type_params),
        args,
        ctor,
        use_span,
    ) {
        Ok(sigma) => sigma.as_map(),
        Err(diagnostic) => {
            diagnostics.push(diagnostic);
            return Some(Type::Error);
        }
    };

    // Apply substitution to alias body.
    //
    // A None body means a parametric alias arrived at substitution without its
    // TypeExpr, which is a programming error at the construction site (normally
    // `from_compiled_for_prelude` always clones the body for parametric aliases).
    // Emit a diagnosable internal-error diagnostic rather than silently returning
    // None and producing a generic "unresolved type" at the call site.
    // Behaviour is identical across debug and release profiles (diagnostic only;
    // no debug_assert panic that would diverge between profiles).
    let Some(body) = alias_entry.type_expr.as_ref() else {
        diagnostics.push(
            Diagnostic::error(format!(
                "internal error: parametric alias '{}' has no body; \
                 please report this",
                alias_entry.name,
            ))
            .with_label(DiagnosticLabel::new(alias_entry.span, "defined here")),
        );
        return None;
    };
    // The body sees the caller's entity namespaces — which at a use site are
    // the real ones, and during the alias-DFS pre-pass are deliberately empty
    // (task 6477; see `resolve_type_alias_expr_with_subst`) — and the caller's span, so a body
    // diagnostic is anchored in the source it will be rendered against rather
    // than in the (possibly PRELUDE) source the body was written in.
    resolve_type_alias_expr_with_subst(
        body,
        &rctx.with_aliases(alias_entry.body_registry(rctx.aliases)),
        &subst,
        diagnostics,
        depth + 1,
        use_span,
    )
}

/// Hard cap on the number of Projection-binding reductions that
/// `normalize_type_guarded` may chain in a single call.
///
/// The cycle guard catches exact-key re-entry (same `(name, args, member)` triple)
/// but cannot catch **polymorphic recursion** where type arguments grow on every
/// substitution step (e.g. a binding `Wrap<P>::M = Wrap<Wrap<P>>::M` produces a
/// strictly-larger args vector each time, so the key never repeats).  A hard depth
/// limit provides a second layer of defence: after `MAX_PROJECTION_REDUCTION_DEPTH`
/// chained Projection→binding reductions the function emits one
/// `UnresolvedType` "associated type reduction too deep" diagnostic and returns
/// `Type::Error`. (reviewer_comprehensive robustness_unbounded_recursion)
///
/// The counter is incremented **only** when recursing on a structure binding
/// (StructureRef and Applied sub-arms of the Projection match), NOT when
/// traversing composite type wrappers (List, Applied-args, etc.) — so legitimate
/// deeply-nested composite types never trip the limit.  A value of 64 accommodates
/// any realistic reduction chain while terminating pathological growth early.
const MAX_PROJECTION_REDUCTION_DEPTH: u32 = 64;

/// Reduce `Type::Projection` nodes by looking up the bound associated type in
/// the compiled template registry. (task 4604 δ, PRD §4.3)
///
/// Walks the entire type tree exhaustively (no `_` wildcard, mirrors
/// [`substitute_type_params`]) so nested projections inside composite types are
/// also reduced. Reduction rules for `Projection{base, member}`:
///
/// - `base = StructureRef(S)` → look up `S`'s `assoc_types` binding for `member`
///   via [`lookup_assoc_type_binding`], then recurse to reduce further.
/// - `base = Applied{name, args}` → look up `name`'s template, build the
///   substitution `{type_params[i] := args[i]}`, apply it to the member binding
///   via [`substitute_type_params`], then recurse.
/// - `base = TypeParam(P)` → irreducible (no concrete args); return the
///   `Projection{TypeParam(P), member}` unchanged (legitimately symbolic).
/// - Any other base, or unknown structure / missing binding → `Type::Error`
///   (poison sentinel WITHOUT a new diagnostic — anti-cascade, the root-cause
///   was already emitted at the producer).
///
/// **Cycle guard** (task 4604 δ, review remediation): self-referential or
/// mutually-recursive bindings (e.g. `A::M = A::M` or `A::M = B::N, B::N = A::M`)
/// would otherwise cause infinite recursion → stack overflow on user DSL input.
/// A stack-scoped visited set keyed on `(structure_name, type_args, member)` detects
/// re-entry: on the second visit the function emits exactly one
/// `DiagnosticCode::UnresolvedType` "recursive associated type …" diagnostic
/// and returns `Type::Error` (anti-cascade poison). Insert-before-recurse /
/// remove-after-unwind prevents false positives on legitimate diamond
/// convergence at sibling positions — mirrors `conformance/mod.rs:973-1035`
/// (`InFlightGuard`'s pop).
///
/// The `type_args` component of the key distinguishes legitimately-nested
/// instantiations of the same generic structure (e.g. `Wrap<Wrap<Prismatic>>`
/// vs. `Wrap<Prismatic>`) so they are NOT conflated into a false cycle.
/// For bare `StructureRef` reductions, `type_args` is empty (`Vec::new()`).
///
/// **Depth limit** (task 4604 δ, review remediation): the cycle guard cannot
/// catch polymorphic recursion where type arguments grow on every substitution
/// step. [`MAX_PROJECTION_REDUCTION_DEPTH`] provides a hard cap on chained
/// binding reductions; see its doc for details.
///
/// The sole production caller is `resolve_qualified_assoc_type`, which already
/// holds `diagnostics` and `span` — no blast-radius change.
pub(crate) fn normalize_type(
    ty: &Type,
    template_registry: &HashMap<String, &TopologyTemplate>,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) -> Type {
    let mut visited: HashSet<(String, Vec<Type>, String)> = HashSet::new();
    normalize_type_guarded(ty, template_registry, &mut visited, diagnostics, span, 0)
}

/// Inner recursive worker for [`normalize_type`].
///
/// `visited` is a stack-scoped set of `(structure_name, type_args, member)` triples
/// currently on the reduction call stack. Re-entry (cycle) is detected when the
/// identical triple is already present; it emits one diagnostic and returns
/// `Type::Error`.  Including `type_args` in the key prevents false positives for
/// legitimately-nested instantiations of the same generic structure at different
/// depths (e.g. `Wrap<Wrap<Prismatic>>::M` outer vs. `Wrap<Prismatic>::M` inner have
/// different `args` so they get distinct keys and do NOT trip the guard).
/// The triple is removed on unwind so sibling reductions of the same triple are
/// not falsely flagged.
///
/// `depth` counts the number of Projection-binding reductions chained so far in
/// this call tree. Incremented only on entering a binding-reduction recursion
/// (StructureRef / Applied sub-arms); composite-arm traversal does NOT increment
/// it. When `depth` exceeds [`MAX_PROJECTION_REDUCTION_DEPTH`] the function emits
/// one `UnresolvedType` "reduction too deep" diagnostic and returns `Type::Error`.
fn normalize_type_guarded(
    ty: &Type,
    template_registry: &HashMap<String, &TopologyTemplate>,
    visited: &mut HashSet<(String, Vec<Type>, String)>,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
    depth: u32,
) -> Type {
    // Hard depth limit: catches polymorphic recursion where the cycle guard cannot
    // fire because the (name, args, member) key grows on every substitution step.
    // Only checks at the top of each call so all call sites see the same limit.
    if depth > MAX_PROJECTION_REDUCTION_DEPTH {
        diagnostics.push(
            Diagnostic::error(
                "associated type reduction too deep — possible polymorphic recursion \
                 in associated-type bindings"
                    .to_string(),
            )
            .with_code(DiagnosticCode::UnresolvedType)
            .with_label(DiagnosticLabel::new(
                span,
                "projection reduction depth exceeded",
            )),
        );
        return Type::Error;
    }
    match ty {
        // ── Projection reduction ────────────────────────────────────────────
        Type::Projection { base, member } => {
            // First, normalize the base itself (handles nested projections).
            // Depth is NOT incremented here — only incremented on entering a
            // binding-reduction recursion (StructureRef / Applied sub-arms below).
            let reduced_base =
                normalize_type_guarded(base, template_registry, visited, diagnostics, span, depth);
            match &reduced_base {
                Type::StructureRef(name) => {
                    // Cycle guard: if (name, Vec::new(), member) is already on the call
                    // stack, we have a self-referential or mutually-recursive binding.
                    // StructureRef carries no instantiation args, so the empty-args key
                    // preserves detection of self-reference (step-9 TEST A) and
                    // mutual-recursion (step-9 TEST B) without conflating with any
                    // Applied arm whose key includes concrete args.
                    // Emit ONE diagnostic and return the poison sentinel.
                    let key = (name.clone(), Vec::new(), member.clone());
                    if visited.contains(&key) {
                        diagnostics.push(
                            Diagnostic::error(format!(
                                "recursive associated type {}::{}",
                                name, member
                            ))
                            .with_code(DiagnosticCode::UnresolvedType)
                            .with_label(DiagnosticLabel::new(
                                span,
                                "cyclic associated type binding",
                            )),
                        );
                        return Type::Error;
                    }
                    // Bare structure base: look up the binding directly.
                    if let Some(template) = template_registry.get(name.as_str()) {
                        let binding = lookup_assoc_type_binding(template, member);
                        // Insert-before-recurse / remove-after-unwind (RAII-style)
                        // so diamond convergence on the same pair at sibling positions
                        // is NOT falsely flagged (mirrors InFlightGuard pop).
                        // Depth incremented: this IS a Projection→binding reduction step.
                        visited.insert(key.clone());
                        let result = normalize_type_guarded(
                            &binding,
                            template_registry,
                            visited,
                            diagnostics,
                            span,
                            depth + 1,
                        );
                        visited.remove(&key);
                        result
                    } else {
                        // Unknown structure — poison without a second diagnostic.
                        Type::Error
                    }
                }
                Type::Applied { name, args } => {
                    // Cycle guard: keyed on (applied_name, concrete_args, member) so
                    // that legitimately-nested instantiations at different depths are
                    // NOT conflated.  E.g. `Wrap<Wrap<Prismatic>>::MotionValue` (outer,
                    // args=[Wrap<Prismatic>]) and `Wrap<Prismatic>::MotionValue` (inner,
                    // args=[Prismatic]) get DISTINCT keys and do not false-trip the
                    // guard.  A genuine self-cycle re-enters with the IDENTICAL
                    // (name, args, member) triple and IS caught.
                    let key = (name.clone(), args.clone(), member.clone());
                    if visited.contains(&key) {
                        diagnostics.push(
                            Diagnostic::error(format!(
                                "recursive associated type {}::{}",
                                name, member
                            ))
                            .with_code(DiagnosticCode::UnresolvedType)
                            .with_label(DiagnosticLabel::new(
                                span,
                                "cyclic associated type binding",
                            )),
                        );
                        return Type::Error;
                    }
                    // Applied base (e.g. `Coupling<Prismatic>`): build the substitution
                    // {type_params[i] := args[i]}, substitute into the member binding,
                    // then recurse to reduce the result (it may itself be a Projection).
                    if let Some(template) = template_registry.get(name.as_str()) {
                        // Bind through the one binder: a zip would silently truncate
                        // on a count mismatch and build a partial substitution, and
                        // nested type args via resolve_type_arg_for_projection can
                        // reach here without passing the resolver's arity gate.
                        // (reviewer_comprehensive robustness_arity)
                        let ctor = TypeCtor {
                            kind: TypeCtorKind::Structure,
                            name,
                        };
                        let subst = match bind_type_args(
                            TypeArity::Declared(&template.type_params),
                            args.clone(),
                            ctor,
                            span,
                        ) {
                            Ok(sigma) => sigma.as_map(),
                            Err(diagnostic) => {
                                diagnostics.push(diagnostic);
                                return Type::Error;
                            }
                        };
                        let binding = lookup_assoc_type_binding(template, member);
                        let substituted = substitute_type_params(&binding, &subst);
                        // Depth incremented: this IS a Projection→binding reduction step.
                        visited.insert(key.clone());
                        let result = normalize_type_guarded(
                            &substituted,
                            template_registry,
                            visited,
                            diagnostics,
                            span,
                            depth + 1,
                        );
                        visited.remove(&key);
                        result
                    } else {
                        // Unknown structure — poison without a second diagnostic.
                        Type::Error
                    }
                }
                Type::TypeParam(_) => {
                    // TypeParam base is irreducible (no concrete args at this call site);
                    // return the Projection unchanged — it is legitimately symbolic.
                    Type::Projection {
                        base: Box::new(reduced_base),
                        member: member.clone(),
                    }
                }
                // Any other base kind (Error, Bool, Scalar, etc.) cannot project —
                // return the poison sentinel without a second diagnostic (anti-cascade).
                _ => Type::Error,
            }
        }

        // ── Composite recursion ─────────────────────────────────────────────
        // Single-inner-Type wrappers: recurse and rebuild, threading visited/depth.
        // Depth is NOT incremented for composite arms — only for Projection→binding
        // reductions above. These arms just traverse the type structure.
        Type::List(inner) => Type::List(Box::new(normalize_type_guarded(
            inner,
            template_registry,
            visited,
            diagnostics,
            span,
            depth,
        ))),
        Type::Set(inner) => Type::Set(Box::new(normalize_type_guarded(
            inner,
            template_registry,
            visited,
            diagnostics,
            span,
            depth,
        ))),
        Type::Keyed(inner) => Type::Keyed(Box::new(normalize_type_guarded(
            inner,
            template_registry,
            visited,
            diagnostics,
            span,
            depth,
        ))),
        Type::Option(inner) => Type::Option(Box::new(normalize_type_guarded(
            inner,
            template_registry,
            visited,
            diagnostics,
            span,
            depth,
        ))),
        Type::Complex(inner) => Type::Complex(Box::new(normalize_type_guarded(
            inner,
            template_registry,
            visited,
            diagnostics,
            span,
            depth,
        ))),
        Type::Range(inner) => Type::Range(Box::new(normalize_type_guarded(
            inner,
            template_registry,
            visited,
            diagnostics,
            span,
            depth,
        ))),

        // Two-inner-Type wrappers.
        Type::Map(key, val) => Type::Map(
            Box::new(normalize_type_guarded(
                key,
                template_registry,
                visited,
                diagnostics,
                span,
                depth,
            )),
            Box::new(normalize_type_guarded(
                val,
                template_registry,
                visited,
                diagnostics,
                span,
                depth,
            )),
        ),
        Type::Field { domain, codomain } => Type::Field {
            domain: Box::new(normalize_type_guarded(
                domain,
                template_registry,
                visited,
                diagnostics,
                span,
                depth,
            )),
            codomain: Box::new(normalize_type_guarded(
                codomain,
                template_registry,
                visited,
                diagnostics,
                span,
                depth,
            )),
        },

        // Function: recurse into each param and the return type.
        Type::Function {
            params,
            return_type,
        } => Type::Function {
            params: params
                .iter()
                .map(|p| {
                    normalize_type_guarded(p, template_registry, visited, diagnostics, span, depth)
                })
                .collect(),
            return_type: Box::new(normalize_type_guarded(
                return_type,
                template_registry,
                visited,
                diagnostics,
                span,
                depth,
            )),
        },

        // Quantity-bearing aggregates: recurse into the quantity slot.
        Type::Point { n, quantity } => Type::Point {
            n: *n,
            quantity: Box::new(normalize_type_guarded(
                quantity,
                template_registry,
                visited,
                diagnostics,
                span,
                depth,
            )),
        },
        Type::Vector { n, quantity } => Type::Vector {
            n: *n,
            quantity: Box::new(normalize_type_guarded(
                quantity,
                template_registry,
                visited,
                diagnostics,
                span,
                depth,
            )),
        },
        Type::Tensor { rank, n, quantity } => Type::Tensor {
            rank: *rank,
            n: *n,
            quantity: Box::new(normalize_type_guarded(
                quantity,
                template_registry,
                visited,
                diagnostics,
                span,
                depth,
            )),
        },
        Type::Matrix { m, n, quantity } => Type::Matrix {
            m: *m,
            n: *n,
            quantity: Box::new(normalize_type_guarded(
                quantity,
                template_registry,
                visited,
                diagnostics,
                span,
                depth,
            )),
        },

        // Union: recurse into each arm.
        Type::Union(arms) => Type::Union(
            arms.iter()
                .map(|a| {
                    normalize_type_guarded(a, template_registry, visited, diagnostics, span, depth)
                })
                .collect(),
        ),

        // Applied: recurse into args (may contain Projections).
        Type::Applied { name, args } => Type::Applied {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| {
                    normalize_type_guarded(a, template_registry, visited, diagnostics, span, depth)
                })
                .collect(),
        },

        // ── Leaves: no inner Type to normalize ─────────────────────────────
        Type::TypeParam(_)
        | Type::ScalarParam(_)
        | Type::Bool
        | Type::Int
        | Type::String
        | Type::Scalar { .. }
        | Type::Enum(_)
        | Type::StructureRef(_)
        | Type::TraitObject(_)
        | Type::Geometry
        // Feature identity token (task 4808 / P1 γ): inner-Type-free leaf.
        | Type::Feature
        | Type::Orientation(_)
        | Type::Frame(_)
        | Type::Transform(_)
        | Type::AffineMap(_)
        | Type::Plane
        | Type::Axis
        | Type::Direction
        | Type::Relation
        | Type::BoundingBox
        | Type::Selector(_)
        | Type::AnySelector
        | Type::Error => ty.clone(),
    }
}

/// Recursively rewrite every node's `result_type` in `expr` in place by
/// applying the type-parameter substitution map `subst`, pre-order.
///
/// Children come from [`CompiledExpr::for_each_child_mut`], which is where a
/// new variant's children are declared. The node-local `match` stays
/// exhaustive (no `_` wildcard) so a new variant must decide whether it
/// carries a `Type` annotation of its own. `StructureInstanceCtor` lets are
/// not children, so any `TypeParam` inside a `lets` subtree is NOT
/// substituted — an accepted α partial-coverage limitation.
///
/// Used during monomorphization (`phase_auto_type_param_resolution`) to
/// rewrite body expressions in cloned generic templates so that all
/// `Type::TypeParam` occurrences in expression nodes are replaced with the
/// resolved concrete `Type::StructureRef` values.
pub(crate) fn substitute_expr_result_types(expr: &mut CompiledExpr, subst: &HashMap<String, Type>) {
    expr.result_type = substitute_type_params(&expr.result_type, subst);

    match &mut expr.kind {
        // Lambda parameter type annotations (e.g. `|x: T| ...` inside a
        // generic body) are not expressions, so substitute them here.
        CompiledExprKind::Lambda { params, .. } => {
            for (_, ty) in params.iter_mut() {
                if let Some(t) = ty {
                    *t = substitute_type_params(t, subst);
                }
            }
        }
        // No `Type` annotation of their own beyond `result_type`.
        CompiledExprKind::Literal(_)
        | CompiledExprKind::ValueRef(_)
        | CompiledExprKind::CrossSubGeometryRef(_)
        | CompiledExprKind::BinOp { .. }
        | CompiledExprKind::UnOp { .. }
        | CompiledExprKind::FunctionCall { .. }
        | CompiledExprKind::Conditional { .. }
        | CompiledExprKind::Match { .. }
        | CompiledExprKind::UserFunctionCall { .. }
        | CompiledExprKind::ListLiteral(_)
        | CompiledExprKind::SetLiteral(_)
        | CompiledExprKind::MapLiteral(_)
        | CompiledExprKind::IndexAccess { .. }
        | CompiledExprKind::MethodCall { .. }
        | CompiledExprKind::Quantifier { .. }
        | CompiledExprKind::OptionSome(_)
        | CompiledExprKind::OptionNone
        | CompiledExprKind::MetaAccess { .. }
        | CompiledExprKind::DeterminacyPredicate { .. }
        | CompiledExprKind::RangeConstructor { .. }
        | CompiledExprKind::AdHocSelector { .. }
        | CompiledExprKind::PurposeReflectiveAggregation { .. }
        | CompiledExprKind::ReflectiveCellList(_)
        | CompiledExprKind::StructureInstanceCtor { .. }
        | CompiledExprKind::VariantCtor { .. }
        | CompiledExprKind::ResolveSelector { .. } => {}
    }

    expr.for_each_child_mut(&mut |child| substitute_expr_result_types(child, subst));
}

/// Resolve a type alias body TypeExpr with parameter substitutions applied.
///
/// Like `resolve_type_alias_expr`, but checks the substitution map first so
/// type parameters in the alias body get replaced with concrete types.
///
/// The `depth` parameter tracks alias expansion depth to prevent stack overflow
/// from recursive parameterized type aliases.
///
/// What the USE SITE contributes to resolving the body (task 6477) is `rctx`'s
/// entity names, which the body may reference, and `use_span`, the offset its
/// diagnostics belong at; `rctx`'s ALIAS names are the body's own scope. See
/// the terminal `Named` arm below.
///
/// `rctx`'s structure and trait sets are EMPTY on the alias-DFS pre-pass path,
/// and that emptiness is a load-bearing DEFERRAL rather than a limitation:
/// structures, traits and enums are not compiled when `phase_aliases` runs, so
/// a body naming one legitimately leaves that phase `resolved_type: None` and
/// is resolved at each use site instead. See `aliases_phase.rs`'s module
/// header — that path "must not be 'fixed' to take the name sets".
///
/// `use_span` is the span of the type expression that triggered this
/// instantiation, in the source of the module the resulting diagnostics will
/// be rendered against.
///
/// Why the body's OWN span is not usable for that: a diagnostic raised
/// while resolving a body joins the CONSUMER module's diagnostic list, but
/// `Diagnostic`/`DiagnosticLabel` carry no module identity — so for a
/// PRELUDE alias a label built from a body span is a raw byte offset into
/// a file the reader never opened. Measured: a 253-byte prelude declaring
/// `pub type W<U> = Hq<U>` produced a label at bytes 247..252 in a 37-byte
/// consumer, ~7x past its end. A consumer that feeds the first label's
/// span straight to `byte_offset_to_line_col` (as reify-cli's
/// since-deleted `mcp_context` did, #6665) trips its
/// `debug_assert!(offset <= source.len())` in debug builds and reports a
/// silently wrong line/col in release.
///
/// No secondary "in alias body, defined here" label accompanies it: spans
/// carry no module identity, so there is no way to tell the same-module
/// body (where such a label would help) from the prelude one (where it
/// would reintroduce exactly the offset this parameter exists to avoid).
///
/// Two residues of the same hazard class are deliberately left alone,
/// both pre-dating this parameter: `resolve_parameterized_alias` anchors its
/// internal-error label at `alias_entry.span`, and the message text still
/// echoes the body's arguments AS WRITTEN (`given 'U'` where the direct
/// spelling says `given 'Real'`).
pub(crate) fn resolve_type_alias_expr_with_subst(
    type_expr: &reify_ast::TypeExpr,
    rctx: &ResolutionCtx,
    subst: &HashMap<String, Type>,
    diagnostics: &mut Vec<Diagnostic>,
    depth: usize,
    use_span: SourceSpan,
) -> Option<Type> {
    if depth > MAX_ALIAS_INSTANTIATION_DEPTH {
        diagnostics.push(
            Diagnostic::error(format!(
                "type alias '{}' exceeds maximum instantiation depth (recursive type alias)",
                type_expr
            ))
            .with_label(DiagnosticLabel::new(type_expr.span, "recursive expansion")),
        );
        return None;
    }
    match &type_expr.kind {
        // Arrow / function type `(T) -> U` (task 4595): recurse over params +
        // return via this same subst-aware resolver and build `Type::Function`,
        // threading `subst` so substituted type params resolve. `?` short-circuits
        // to None if any sub-part is unresolvable (deferred like an unresolved
        // alias body).
        reify_ast::TypeExprKind::Function {
            params,
            return_type,
        } => {
            let mut resolved_params = Vec::with_capacity(params.len());
            for p in params {
                resolved_params.push(resolve_type_alias_expr_with_subst(
                    p,
                    rctx,
                    subst,
                    diagnostics,
                    depth,
                    use_span,
                )?);
            }
            let resolved_return = resolve_type_alias_expr_with_subst(
                return_type,
                rctx,
                subst,
                diagnostics,
                depth,
                use_span,
            )?;
            Some(Type::Function {
                params: resolved_params,
                return_type: Box::new(resolved_return),
            })
        }
        reify_ast::TypeExprKind::DimensionalOp { op, left, right } => {
            let left_dim =
                resolve_type_alias_expr_to_dimension(left, rctx.aliases, Some(subst), diagnostics)?;
            let right_dim = resolve_type_alias_expr_to_dimension(
                right,
                rctx.aliases,
                Some(subst),
                diagnostics,
            )?;
            let result_dim = if matches!(op, reify_ast::DimOp::Mul) {
                left_dim.mul(&right_dim)
            } else {
                left_dim.div(&right_dim)
            };
            Some(Type::Scalar {
                dimension: result_dim,
            })
        }
        reify_ast::TypeExprKind::Named { name, type_args } => {
            // Check substitution map first (type parameters)
            if let Some(ty) = subst.get(name.as_str()) {
                return Some(ty.clone());
            }
            // A parameterized builtin (`List<T>`, `Vector3<Q>`, …) resolves
            // through the one builtin resolver's alias-body path: its slots
            // see this body's bindings, and a dimension slot bound to a use-site
            // type parameter is classified against the use site's parameters.
            if !type_args.is_empty()
                && let Some(ty) = resolve_parameterized_builtin_type(
                    name,
                    type_args,
                    rctx,
                    Some(AliasBodySubst {
                        sigma: subst,
                        depth,
                        use_span,
                    }),
                    diagnostics,
                    use_span,
                )
            {
                return Some(ty);
            }
            // Check for user-defined parameterized alias instantiation
            if !type_args.is_empty()
                && let Some(alias_entry) = rctx.aliases.lookup(name)
                && !alias_entry.type_params.is_empty()
            {
                // Resolve type args with current substitutions applied, then
                // bind them through the one binder (anchored at the use site,
                // #6477's rule) to build the inner substitution for the target
                // alias body.
                let mut args: Vec<Type> = Vec::with_capacity(type_args.len());
                for arg_expr in type_args {
                    args.push(resolve_type_alias_expr_with_subst(
                        arg_expr,
                        rctx,
                        subst,
                        diagnostics,
                        depth,
                        use_span,
                    )?);
                }
                let ctor = TypeCtor {
                    kind: TypeCtorKind::Alias,
                    name: &alias_entry.name,
                };
                let inner_subst = match bind_type_args(
                    TypeArity::Declared(&alias_entry.type_params),
                    args,
                    ctor,
                    use_span,
                ) {
                    Ok(sigma) => sigma.as_map(),
                    Err(diagnostic) => {
                        diagnostics.push(diagnostic);
                        return Some(Type::Error);
                    }
                };
                let body = alias_entry.type_expr.as_ref()?;
                return resolve_type_alias_expr_with_subst(
                    body,
                    &rctx.with_aliases(alias_entry.body_registry(rctx.aliases)),
                    &inner_subst,
                    diagnostics,
                    depth + 1,
                    use_span,
                );
            }
            // Builtins, the alias registry, and the USE SITE's entity
            // namespaces (task 6477).
            //
            // These sets used to be hard-coded EMPTY here, under a comment
            // asserting an alias body "should only refer to builtins/aliases".
            // That premise was never true — `type AL<T> = Option<SomeEnum>` is
            // legal — and #6259 already invalidated it for the NON-parametric
            // path. Until it was corrected here, every parametric alias whose
            // body named any of the four entity kinds failed at every use site
            // with `unresolved type: AL<Args>`, module-locally as well as
            // across the prelude boundary.
            //
            // Resolving against the USE SITE's namespaces (rather than a
            // snapshot taken where the alias was declared) is the correct rule,
            // not capture: #6259 recorded the governing decision that alias
            // bodies get NO separate name-resolution rule — the body resolves
            // through the same path the direct spelling takes, at the same use
            // site, including under shadowing. `parametric_alias_entity_body_\
            // use_site` and `parametric_alias_body_shadow_parity` pin it.
            // That rule covers the ENTITY namespaces only: the body's ALIAS
            // names resolve in `rctx`'s aliases, which for an imported
            // parametric alias is the defining module's captured
            // `body_registry` (#10297).
            //
            // The alias-DFS pre-pass passes empty sets and so is unaffected;
            // the emptiness there is a deferral, not a gap.
            //
            // Enum names come from `rctx`'s enum fallback below, the same
            // channel the
            // non-parametric `resolve_type_expr` tail uses.
            //
            // The span handed to the resolver is the USE SITE's, not this
            // body's: the E_TYPE_ARG_ON_TRAIT label it can raise joins the
            // consumer module's diagnostics, and a prelude body's span is a
            // raw offset into a file that reader never opened (see
            // `use_span` in this function's doc).
            //
            // The alias's own params arrive through `subst`, checked at the top
            // of this arm, so the context passed here has NO parameter in
            // scope: a body must never see the use site's parameter scope
            // (pinned by `parametric_alias_body_param_hygiene`).
            //
            // `resolve_arg` recurses through THIS resolver, so an applied
            // entity's type arguments keep arriving with `subst` bound — the
            // alias's own params stay resolvable inside them, and nothing
            // ambient leaks in. The argument recursion counts as a level
            // (`depth + 1`) rather than reusing `depth`: it re-enters this
            // same resolver, so counting it keeps the guard a true upper bound
            // on nesting, and MAX_ALIAS_INSTANTIATION_DEPTH (64) is far above
            // any nesting a real alias body carries.
            resolve_entity_name_with_shadowing(
                name,
                type_args,
                &rctx.without_params(),
                diagnostics,
                use_span,
                &mut |arg_expr, arg_diagnostics| {
                    resolve_type_alias_expr_with_subst(
                        arg_expr,
                        rctx,
                        subst,
                        arg_diagnostics,
                        depth + 1,
                        use_span,
                    )
                },
            )
        }
        reify_ast::TypeExprKind::IntegerLiteral(n) => {
            diagnostics.push(
                Diagnostic::error(format!(
                    "integer literal `{}` is only allowed as a type argument of `Tensor` or `Matrix`",
                    n
                ))
                .with_label(DiagnosticLabel::new(type_expr.span, "integer literal not allowed in this position")),
            );
            None
        }
        // Auto type-args cannot be resolved to a concrete type here;
        // `auto:` is resolved only at sub-component call-sites (auto_type_param_phase.rs).
        reify_ast::TypeExprKind::Auto { .. } => None,
        // Qualified assoc-type refs cannot be resolved here;
        // resolution deferred to task ιₑ.
        reify_ast::TypeExprKind::QualifiedAssoc { .. } => None,
    }
}

/// Outcome of classifying the argument of a dimension slot
/// ([`SlotKind::Dimension`]: `Scalar<_>`, `Vector3<_>`, `Point3<_>`), task ε.
///
/// Produced by [`classify_dim_slot`] on both paths of
/// [`resolve_parameterized_builtin_type`].
enum DimSlotClass<'a> {
    /// The arg names a dimension-kinded type parameter (value: its name); the
    /// slot resolves to `ScalarParam(name)`.
    DimParam(&'a str),
    /// The arg names a type parameter that is NOT dimension-kinded (value: its
    /// name); the resolver pushes `DimParamKind` and returns
    /// `Some(Type::Error)` (anti-cascade poison).
    KindMisuse(&'a str),
    /// Anything else: resolved as a dimension expression by
    /// [`resolve_type_alias_expr_to_dimension`].
    Concrete,
}

/// Classify a dimension slot's argument against `rctx`'s type parameters, the
/// one classifier for every [`SlotKind::Dimension`] row on both paths (task ε).
///
/// At a use site (`sigma` is `None`) a bare `Named` arg is checked by its own
/// name. In an alias body (`sigma` is the body's binding) a bare arg is a
/// parameter only when the body binds it to one:
///
/// - bound to `Type::TypeParam(n)`, it is checked by `n`, a use-site name,
///   against `rctx`'s use-site parameters;
/// - bound to `Type::ScalarParam(n)`, which an outer alias binds when it passes
///   a dimension-kinded `n` through a dimension slot of its own
///   (`type W<P> = A<Scalar<P>>`), it is `DimParam(n)`: that form is only ever
///   built for a dimension-kinded parameter, so nothing is left to check.
///
/// A name the body does not bind is `Concrete`: a body never sees a use-site
/// parameter it was not handed (hygiene).
fn classify_dim_slot<'a>(
    type_arg: &'a reify_ast::TypeExpr,
    rctx: &ResolutionCtx,
    sigma: Option<&'a HashMap<String, Type>>,
) -> DimSlotClass<'a> {
    let reify_ast::TypeExprKind::Named {
        name: n,
        type_args: inner,
    } = &type_arg.kind
    else {
        return DimSlotClass::Concrete;
    };
    if !inner.is_empty() {
        return DimSlotClass::Concrete;
    }
    let n = match sigma {
        None => n.as_str(),
        Some(sigma) => match sigma.get(n.as_str()) {
            Some(Type::TypeParam(bound)) => bound.as_str(),
            Some(Type::ScalarParam(bound)) => return DimSlotClass::DimParam(bound),
            _ => return DimSlotClass::Concrete,
        },
    };
    if rctx.dim_params.contains(n) {
        DimSlotClass::DimParam(n)
    } else if rctx.type_params.contains(n) {
        DimSlotClass::KindMisuse(n)
    } else {
        DimSlotClass::Concrete
    }
}

/// The alias body being instantiated: its params' bindings, the instantiation
/// depth and the use site's span.
#[derive(Clone, Copy)]
pub(crate) struct AliasBodySubst<'a> {
    sigma: &'a HashMap<String, Type>,
    depth: usize,
    use_span: SourceSpan,
}

/// Resolve `name<type_args>` when `name` is a parameterized builtin type
/// constructor (a row of
/// [`PARAMETERIZED_BUILTIN_TYPES`](crate::parameterized_builtins::PARAMETERIZED_BUILTIN_TYPES)), at a use site
/// (`subst` is `None`) or inside an alias body being instantiated (`subst` is
/// that body's [`AliasBodySubst`]).
///
/// Each type argument resolves by its row's [`SlotKind`], the same way on both
/// paths except for which full-type resolver a full-type slot recurses into:
///
/// - [`SlotKind::Type`]: [`resolve_type_expr`] at a use site,
///   [`resolve_type_alias_expr_with_subst`] in an alias body;
/// - [`SlotKind::TypeWithoutDimParams`] (`Range`): the same, with no
///   dimension-kinded parameter in scope;
/// - [`SlotKind::IntLiteral`] (`Tensor`, `Matrix`): an integer literal;
/// - [`SlotKind::Dimension`] (`Scalar`, `Vector3`, `Point3`): classified by
///   [`classify_dim_slot`]. A dimension-kinded parameter gives
///   `Type::ScalarParam`; a parameter that is not dimension-kinded gives one
///   `DimParamKind` error and `Some(Type::Error)`, labelled at the argument at
///   a use site and at the use site's span in an alias body; anything else
///   resolves through [`resolve_type_alias_expr_to_dimension`].
///
/// Returns `None` without a diagnostic when `name` is not a row. A count of
/// `type_args` that does not match the row's arity is one coded
/// `E_TYPE_ARG_ARITY` diagnostic at `span` and `Some(Type::Error)` (PRD
/// docs/prds/v0_6/generic-instantiation-and-call-binding.md D5). Returns `None`
/// as soon as a slot fails. A failing slot has pushed a diagnostic unless it is a full-type slot
/// whose resolver returned `None` silently, as [`resolve_type_expr`] does for
/// an unknown name. So callers may infer "a row matched and failed" from new
/// diagnostics, but not the converse.
pub(crate) fn resolve_parameterized_builtin_type(
    name: &str,
    type_args: &[reify_ast::TypeExpr],
    rctx: &ResolutionCtx,
    subst: Option<AliasBodySubst<'_>>,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) -> Option<Type> {
    let row = parameterized_builtin(name)?;
    let ctor = TypeCtor {
        kind: TypeCtorKind::Builtin,
        name: row.name,
    };
    if let Err(diagnostic) =
        check_type_arity(&TypeArity::Fixed(row.arity()), type_args.len(), ctor, span)
    {
        diagnostics.push(diagnostic);
        return Some(Type::Error);
    }
    let sigma = subst.map(|s| s.sigma);
    let mut values = Vec::with_capacity(type_args.len());
    for (kind, arg) in row.slots.iter().zip(type_args) {
        let value = match *kind {
            SlotKind::Type => {
                SlotValue::Type(resolve_full_type_slot(arg, rctx, subst, diagnostics)?)
            }
            SlotKind::TypeWithoutDimParams => SlotValue::Type(resolve_full_type_slot(
                arg,
                &rctx.without_dim_params(),
                subst,
                diagnostics,
            )?),
            SlotKind::IntLiteral(slot) => SlotValue::Int(expect_integer_literal_type_arg(
                arg,
                row.name,
                slot,
                diagnostics,
            )?),
            SlotKind::Dimension => match classify_dim_slot(arg, rctx, sigma) {
                DimSlotClass::DimParam(n) => SlotValue::Type(Type::ScalarParam(n.to_string())),
                DimSlotClass::KindMisuse(n) => {
                    diagnostics.push(
                        Diagnostic::error(format!(
                            "non-dimension-kinded type parameter '{}' used in a dimension slot \
                             of `{}`; declare it with a `Dimension` bound: `{}: Dimension`",
                            n, row.name, n
                        ))
                        .with_code(DiagnosticCode::DimParamKind)
                        .with_label(DiagnosticLabel::new(
                            subst.map_or(arg.span, |s| s.use_span),
                            "this type parameter is not dimension-kinded",
                        )),
                    );
                    return Some(Type::Error);
                }
                DimSlotClass::Concrete => {
                    let dimension = resolve_type_alias_expr_to_dimension(
                        arg,
                        rctx.aliases,
                        sigma,
                        diagnostics,
                    )?;
                    SlotValue::Type(Type::Scalar { dimension })
                }
            },
        };
        values.push(value);
    }
    Some(row.instantiate(values))
}

/// Resolve a full-type slot of a parameterized builtin with the full-type
/// resolver of the path `subst` names.
fn resolve_full_type_slot(
    arg: &reify_ast::TypeExpr,
    rctx: &ResolutionCtx,
    subst: Option<AliasBodySubst<'_>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    match subst {
        None => resolve_type_expr(arg, rctx, diagnostics),
        Some(s) => {
            resolve_type_alias_expr_with_subst(arg, rctx, s.sigma, diagnostics, s.depth, s.use_span)
        }
    }
}

/// Pull an unsigned integer out of a type-arg position that requires one
/// (`Tensor<rank, n, Q>`, `Matrix<m, n, Q>`). Emits a diagnostic and returns
/// `None` when the arg is not a `TypeExprKind::IntegerLiteral`.
fn expect_integer_literal_type_arg(
    type_expr: &reify_ast::TypeExpr,
    constructor: &str,
    slot: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<usize> {
    match &type_expr.kind {
        reify_ast::TypeExprKind::IntegerLiteral(n) => Some(*n as usize),
        _ => {
            diagnostics.push(
                Diagnostic::error(format!(
                    "`{}` expects an integer literal for `{}`, found `{}`",
                    constructor, slot, type_expr
                ))
                .with_label(DiagnosticLabel::new(
                    type_expr.span,
                    "expected integer literal",
                )),
            );
            None
        }
    }
}

/// Collect all leaf type names referenced in a TypeExpr tree.
/// For `DimensionalOp`, recurses into both operands. For `Named`, returns the name
/// followed by recursed type_args.
pub(crate) fn collect_type_expr_names(type_expr: &reify_ast::TypeExpr) -> Vec<String> {
    match &type_expr.kind {
        // A function / arrow type `(T) -> U` (task 4595) contributes the names of
        // its parameter types and its return type (recursed), so dep-graph edges
        // through an arrow type are preserved.
        reify_ast::TypeExprKind::Function {
            params,
            return_type,
        } => params
            .iter()
            .flat_map(collect_type_expr_names)
            .chain(collect_type_expr_names(return_type))
            .collect(),
        reify_ast::TypeExprKind::DimensionalOp { left, right, .. } => collect_type_expr_names(left)
            .into_iter()
            .chain(collect_type_expr_names(right))
            .collect(),
        reify_ast::TypeExprKind::Named { name, type_args } => std::iter::once(name.clone())
            .chain(type_args.iter().flat_map(collect_type_expr_names))
            .collect(),
        // Integer-literal type-args contribute no type *names* to dependency graphs.
        reify_ast::TypeExprKind::IntegerLiteral(_) => Vec::new(),
        // Auto type-args contribute the bound name (e.g. `Seal` in `auto: Seal`) so that
        // trait/type-name references are preserved in dependency graphs.
        // Resolution happens at sub-component call-sites (auto_type_param_phase.rs); only the name is surfaced here.
        reify_ast::TypeExprKind::Auto { bound, .. } => vec![bound.clone()],
        // Qualified assoc-type refs contribute the base names (recursed), the member name,
        // and the trait disambiguator name (if present) so that dep-graph edges are preserved.
        // Resolution is deferred to task ιₑ.
        //
        // Note: `member` and `trait_name` are not top-level type names; they are the
        // associated-type member and optional trait-disambiguation identifiers within a
        // `Base::Member` / `Base::(Trait::Member)` path.  They are included here
        // intentionally to ensure forward-compatibility dep-graph edges — the sole current
        // consumer (alias-dependency resolution) filters by `alias_decls.contains_key`, so
        // spurious entries are harmless today.  Task ιₑ will replace this placeholder with
        // proper resolved-assoc-type dep tracking and can narrow the set at that point.
        reify_ast::TypeExprKind::QualifiedAssoc {
            base,
            trait_name,
            member,
        } => {
            let mut names = collect_type_expr_names(base);
            names.push(member.clone());
            if let Some(t) = trait_name {
                names.push(t.clone());
            }
            names
        }
    }
}

/// DFS-resolve a type alias, detecting cycles via a resolving-set.
///
/// - If already in the registry → skip (already resolved).
/// - If in the resolving set → emit circular error, register with None.
/// - Otherwise: resolve dependencies first, then resolve this alias.
///
/// The bodies and type-parameter heads resolve with the module's enum
/// `shadow` and no structure, trait or parameter in scope.
pub(crate) fn resolve_alias_dfs(
    name: &str,
    alias_decls: &HashMap<String, &reify_ast::TypeAliasDecl>,
    alias_registry: &mut TypeAliasRegistry,
    shadow: &EnumShadow,
    resolving: &mut HashSet<String>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let shadow_only = ResolutionCtx::empty().with_enum_shadow(shadow);
    // Already resolved (or registered as cycle-error placeholder)
    if alias_registry.lookup(name).is_some() {
        return;
    }
    // Not a declared alias
    let Some(decl) = alias_decls.get(name) else {
        return;
    };
    // Cycle detected: name is already being resolved up the call stack
    if !resolving.insert(name.to_string()) {
        diagnostics.push(
            Diagnostic::error(format!("circular type alias '{}'", name))
                .with_label(DiagnosticLabel::new(decl.span, "forms a cycle")),
        );
        // Register placeholder to prevent re-processing
        let type_params = provisional_type_params(&decl.type_params, &shadow_only);
        let entry = TypeAliasEntry {
            name: name.to_string(),
            resolved_type: None,
            type_params,
            type_expr: Some(decl.type_expr.clone()),
            body_scope: None,
            is_pub: decl.is_pub,
            span: decl.span,
            content_hash: decl.content_hash,
        };
        let _ = alias_registry.register(entry);
        return;
    }

    // Resolve dependencies first (only those that are aliases)
    let dep_names = collect_type_expr_names(&decl.type_expr);
    for dep in &dep_names {
        if alias_decls.contains_key(dep.as_str()) {
            resolve_alias_dfs(
                dep,
                alias_decls,
                alias_registry,
                shadow,
                resolving,
                diagnostics,
            );
        }
    }

    // Now resolve this alias (dependencies should be in the registry).
    // Use Propagate for non-parametric aliases so inner-arg errors surface
    // immediately; Defer for parametric aliases where the body re-resolves
    // at instantiation time.
    let inner_diag_policy = if decl.type_params.is_empty() {
        AliasInnerDiagPolicy::Propagate
    } else {
        AliasInnerDiagPolicy::Defer
    };
    let resolved = resolve_type_alias_expr(
        &decl.type_expr,
        &shadow_only.with_aliases(alias_registry),
        diagnostics,
        inner_diag_policy,
    );
    let type_params = provisional_type_params(&decl.type_params, &shadow_only);
    let entry = TypeAliasEntry {
        name: name.to_string(),
        resolved_type: resolved,
        type_params,
        type_expr: Some(decl.type_expr.clone()),
        body_scope: None,
        is_pub: decl.is_pub,
        span: decl.span,
        content_hash: decl.content_hash,
    };
    // May fail if cycle detection already registered this name — that's OK
    let _ = alias_registry.register(entry);

    resolving.remove(name);
}

/// The lowering of the default of `params[index]` when it names no builtin: a
/// type parameter when it is a bare name of a parameter declared EARLIER in
/// `params`; else the shadowing enum when the shadow set holds the bare name,
/// the enum is not generic (see [`EnumShadow`]) and neither this parameter nor
/// a later one takes the name (a type parameter outranks the shadow, as in the
/// resolver); else a `StructureRef`.
fn non_builtin_default(
    name: &str,
    type_args: &[reify_ast::TypeExpr],
    params: &[reify_ast::TypeParamDecl],
    index: usize,
    rctx: &ResolutionCtx,
) -> Type {
    let (earlier, own_or_later) = params.split_at(index);
    let is_earlier_sibling = earlier.iter().any(|p| p.name == name);
    if is_earlier_sibling && type_args.is_empty() {
        return Type::TypeParam(name.to_string());
    }
    let is_sibling = is_earlier_sibling || own_or_later.iter().any(|p| p.name == name);
    let is_generic_shadowing_enum = rctx.shadow.generic.contains(name);
    if !is_sibling && !is_generic_shadowing_enum && names_shadowing_enum(name, type_args, rctx) {
        Type::Enum(name.to_string())
    } else {
        Type::StructureRef(name.to_string())
    }
}

/// A written type parameter's bounds, each a trait reference with no arguments.
fn trait_bounds_of(decl: &reify_ast::TypeParamDecl) -> Vec<reify_ir::TraitBound> {
    decl.bounds
        .iter()
        .map(|b| reify_ir::TraitBound {
            trait_ref: reify_ir::TraitRef {
                name: b.clone(),
                type_args: vec![],
            },
        })
        .collect()
}

/// The provisional lowering of a written type-parameter list, made without the
/// module's entity names: a default is a builtin, an earlier sibling, a shadowing
/// non-generic enum, or else a guessed `StructureRef`. It is read only where
/// those names are not bound yet (the enum-head seed, the alias DFS) and as
/// [`ctor_type_params`]' Lower-mode and unresolved fallback; [`lower_type_params`]
/// is the full lowering.
pub(crate) fn provisional_type_params(
    decls: &[reify_ast::TypeParamDecl],
    rctx: &ResolutionCtx,
) -> Vec<reify_ir::TypeParam> {
    decls
        .iter()
        .enumerate()
        .map(|(index, d)| {
            let bounds = trait_bounds_of(d);
            // Resolve a named default: a builtin type first; then a bare earlier
            // sibling as a type parameter; then a bare non-generic shadowing enum
            // from the shadow set, unless a sibling type parameter has that name;
            // else a StructureRef (a concrete name, not a type variable).
            // DimensionalOp/IntegerLiteral/Auto cannot appear as type-parameter defaults —
            // the grammar restricts those to type_arg_list slots, so those arms are unreachable.
            // QualifiedAssoc defaults (e.g. `T = Beam::Material`) are valid grammar but
            // resolution to a concrete Type is deferred to task ιₑ; they produce None here.
            let default = d.default.as_ref().and_then(|te| match &te.kind {
                reify_ast::TypeExprKind::Named { name, type_args } => {
                    Some(resolve_type_name(name).unwrap_or_else(|| {
                        non_builtin_default(name, type_args, decls, index, rctx)
                    }))
                }
                reify_ast::TypeExprKind::DimensionalOp { .. } => {
                    unreachable!(
                        "dimensional operator cannot appear as a type-parameter default; \
                             the grammar restricts dimensional operators to type_arg_list slots"
                    )
                }
                reify_ast::TypeExprKind::IntegerLiteral(_) => {
                    unreachable!(
                        "integer literal cannot appear as a type-parameter default; \
                             the grammar restricts integer literals to type_arg_list slots"
                    )
                }
                reify_ast::TypeExprKind::Auto { .. } => {
                    unreachable!(
                        "auto type-arg cannot appear as a type-parameter default; \
                             the grammar restricts auto_type_arg to type_arg_list slots"
                    )
                }
                // QualifiedAssoc defaults (e.g. `structure def Foo<T = Beam::Material>`) are
                // valid grammar; resolution to a concrete Type is deferred to task ιₑ.
                reify_ast::TypeExprKind::QualifiedAssoc { .. } => None,
                // Function-typed defaults (e.g. `structure def Foo<T = (A) -> B>`) are
                // valid grammar (task 4595) but are not resolved as a type-parameter
                // default here; produce None, consistent with QualifiedAssoc.
                reify_ast::TypeExprKind::Function { .. } => None,
            });
            reify_ir::TypeParam {
                name: d.name.clone(),
                bounds,
                default,
            }
        })
        .collect()
}

// ─── task 4603 γ: applied-type-arg arity/bound checker ───────────────────────

/// Walk a resolved `Type` recursively and invoke `f` for every
/// `Type::Applied { name, args }` node encountered.
///
/// Descends into the element/inner types of all parametric variants so that
/// nested applications like `List<Coupling<Prismatic>>` are captured.
/// `f` is called for the outer `Applied` node first, then for any `Applied`
/// nodes inside its `args` (depth-first pre-order).
///
/// Used by `phase_pending_bound_checks` (entities_phase.rs) to sweep each
/// structure template's `value_cell.cell_type` for applied-structure nodes
/// that need arity and bound validation.
pub(crate) fn walk_type_for_applied<'a>(ty: &'a Type, f: &mut impl FnMut(&'a str, &'a [Type])) {
    match ty {
        Type::Applied { name, args } => {
            f(name, args);
            for arg in args {
                walk_type_for_applied(arg, f);
            }
        }
        Type::List(inner) | Type::Set(inner) | Type::Option(inner) | Type::Keyed(inner)
        | Type::Range(inner) | Type::Complex(inner) => {
            walk_type_for_applied(inner, f);
        }
        Type::Map(key, val) => {
            walk_type_for_applied(key, f);
            walk_type_for_applied(val, f);
        }
        Type::Field { domain, codomain } => {
            walk_type_for_applied(domain, f);
            walk_type_for_applied(codomain, f);
        }
        Type::Point { quantity, .. }
        | Type::Vector { quantity, .. }
        | Type::Tensor { quantity, .. }
        | Type::Matrix { quantity, .. } => {
            walk_type_for_applied(quantity, f);
        }
        Type::Union(variants) => {
            for v in variants {
                walk_type_for_applied(v, f);
            }
        }
        Type::Function { params, return_type } => {
            for p in params {
                walk_type_for_applied(p, f);
            }
            walk_type_for_applied(return_type, f);
        }
        Type::Projection { base, .. } => {
            walk_type_for_applied(base, f);
        }
        // Leaf types — no inner types to recurse into.
        Type::Bool
        | Type::Int
        | Type::String
        | Type::Scalar { .. }
        | Type::Enum(_)
        | Type::TypeParam(_)
        | Type::StructureRef(_)
        | Type::TraitObject(_)
        | Type::Geometry
        // Feature identity token (task 4808 / P1 γ): inner-Type-free leaf.
        | Type::Feature
        | Type::ScalarParam(_)
        | Type::Orientation(_)
        | Type::Frame(_)
        | Type::Transform(_)
        | Type::AffineMap(_)
        | Type::Direction
        | Type::BoundingBox
        | Type::Plane
        | Type::Axis
        | Type::Selector(_)
        | Type::AnySelector
        | Type::Relation
        | Type::Error => {}
    }
}

/// Check bounds for a `Type::Applied { name, args }` node found in a
/// structure value-cell type.
///
/// Called from `phase_pending_bound_checks` (entities_phase.rs) after all structures
/// are compiled and the combined `template_registry` + `trait_registry` are available.
///
/// ## Binding
///
/// Looks up `name` in `template_registry`.  If absent (external / unknown structure)
/// returns silently — the use will have produced a diagnostic elsewhere.  If present,
/// the args are bound through `type_args::bind_type_args` (PRD
/// docs/prds/v0_6/generic-instantiation-and-call-binding.md §6.1). An annotation's
/// `Applied` was already bound when it resolved, so a count out of range here is a
/// compiler-built `Applied` that is not complete: it is reported, never zipped
/// silently (INV-α2), and the bound check is skipped.
///
/// ## Bound check
///
/// For each (bound arg, type_param) pair:
///
/// - The arg is judged by the shared `type_arg_bound_violations`: forwarded type
///   params are skipped, a user-declared type must declare conformance to every
///   bound, and a builtin type is rejected against every bound that names a
///   trait unless `binding` says it may be a placeholder.
/// - This site adds `DiagnosticCode::TypeArgBound` to each resulting diagnostic.
///
/// The caller walks every value cell, so an un-annotated `let` reaches here with
/// an inferred `cell_type`, and `binding` comes from `value_cell_builtin_binding`.
/// `let c = couple(a, 2.0)` with `a : Axis` types to `Coupling<Axis>`, and that
/// `Axis` is a real violation. `let h = mk(box(..))` through a generic `mk` can
/// type to `Holder<Real>`, where `Real` is the geometry placeholder.
///
/// PRD mnemonic: E_TYPE_ARG_ARITY / E_TYPE_ARG_BOUND.
pub(crate) fn check_applied_type_arg_bounds(
    name: &str,
    args: &[Type],
    binding: BuiltinBinding,
    registries: TypeArgBoundRegistries<'_>,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) {
    let target = match registries.templates.get(name) {
        Some(t) => t,
        None => return, // External / unknown structure — skip without error.
    };

    let ctor = TypeCtor {
        kind: TypeCtorKind::Structure,
        name,
    };
    let sigma = match bind_type_args(
        TypeArity::Declared(&target.type_params),
        args.to_vec(),
        ctor,
        span,
    ) {
        Ok(sigma) => sigma,
        Err(diagnostic) => {
            diagnostics.push(diagnostic);
            return;
        }
    };

    for (arg, tp) in sigma.args().iter().zip(&target.type_params) {
        diagnostics.extend(
            type_arg_bound_violations(arg, tp, name, binding, registries, span)
                .into_iter()
                .map(|d| d.with_code(DiagnosticCode::TypeArgBound)),
        );
    }
}

// ─── task 4796 — def-site validation guard for pub parametric aliases ─────────

/// Validate a single pub parametric alias at its definition site.
///
/// Called by `phase_validate_pub_parametric_alias_defs` (aliases_phase.rs)
/// for every user-declared `pub` alias whose `type_params` is non-empty.
///
/// # Case (a) — name-existence check (step-2)
///
/// `collect_type_expr_names(body)` yields every referenced type name in the
/// alias body (e.g. {Q, Time} for `Q / Time`).  Each name that is NOT the
/// alias's own type param goes to [`type_name_is_known`] in isolation; a name
/// that is known nowhere gets a def-site `UnresolvedType` Error at
/// `entry.span`.
///
/// The question "which namespaces exist here?" is answered by the RESOLVER,
/// not by a list maintained here — see [`type_name_is_known`].  Task #6477
/// exists because the two drifted: this guard had no enum arm while the
/// resolver had its enum fallback, so `pub type G<T> = Option<SomeEnum>`
/// failed its own definition site with "references unknown name" for a plainly
/// declared name.  The enums arrive through the context's enum fallback rather than
/// a lookup of this guard's own for exactly that reason.
///
/// Resolving names in isolation (rather than re-resolving the whole body)
/// avoids false-positives on valid `Rate<Q>=Q/Time` (Q is a free param; the
/// DimensionalOp arm defers inner diagnostics for free params — task 4792/S2).
///
/// # Case (c) — pub-names-non-pub check (task 10297)
///
/// In the same walk, a name that is an alias this module declares without
/// `pub` gets a def-site `DiagnosticCode::NonPubAliasInPubAlias` Error at
/// `entry.span`. This is a visibility policy, not a guard against a failure:
/// the exported body scope carries the non-pub alias, so an importer would
/// resolve the body correctly, but a pub alias's meaning must not depend on a
/// name its importers cannot see. An alias seeded into the module (stdlib or
/// import) is pub where it is declared, so it is allowed. So is an alias
/// named like a builtin type, which the body's name never resolves to (the
/// builtin takes precedence).
///
/// # Case (b) — param-bound check (step-4)
///
/// Resolve the alias body to a `Type` (keeping alias params free as
/// `Type::TypeParam`), then `walk_type_for_applied` to enumerate
/// `Type::Applied{name, args}` positions.  For each arg at position `i`
/// that is `TypeParam(p)`, look up p's DECLARED bounds from
/// `entry.type_params` and verify that each bound required by the target's
/// i-th type param is satisfied; on failure push a def-site
/// `DiagnosticCode::TypeArgBound` Error at `entry.span`.
///
/// This is the def-site analog of `check_applied_type_arg_bounds` (which
/// deliberately SKIPS `Type::TypeParam` args because those are enforced at
/// the concrete use-site — entity.rs comment "bounds enforced at the
/// concrete instantiation site").  At the definition site the param IS the
/// subject of the check.
pub(crate) fn validate_pub_parametric_alias_def_site(
    entry: &TypeAliasEntry,
    rctx: &ResolutionCtx,
    enum_defs: &EnumTable,
    template_registry: &HashMap<String, &TopologyTemplate>,
    trait_registry: &HashMap<String, &CompiledTrait>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let body = match &entry.type_expr {
        Some(te) => te,
        None => return, // no body to validate (should not happen for parametric aliases)
    };

    // Collect the alias's own type-param names so we can skip them.
    let type_param_names: HashSet<&str> = entry
        .type_params
        .iter()
        .map(|tp| tp.name.as_str())
        .collect();

    // ── Case (a): name-existence check ────────────────────────────────────────
    // Emit an error for each name referenced in the body that is not the alias's
    // own type param and is known in no namespace.  Track seen names (as owned
    // Strings) to suppress duplicate errors for the same name across the body.
    //
    // The enum fallback is what puts ENUMS in front of `type_name_is_known`:
    // the resolver reads enums from the context's fallback, so deriving one
    // from `enum_defs` here is how this guard asks about them through the same
    // channel every other caller uses instead of keeping its own arm. It is
    // scoped to case (a) alone — case (b) below deliberately keeps its existing
    // "body did not reduce to a Type ⇒ skip the bound check" behaviour.
    {
        let enum_fallback = EnumFallback::of(enum_defs);
        let rctx = &rctx.with_enum_fallback(&enum_fallback);
        let mut seen: HashSet<String> = HashSet::new();
        for name in collect_type_expr_names(body) {
            if !seen.insert(name.clone()) {
                continue; // already checked this name
            }
            if type_param_names.contains(name.as_str()) {
                continue; // own type param — valid at def site
            }
            if !type_name_is_known(&name, rctx) {
                diagnostics.push(
                    Diagnostic::error(format!(
                        "type alias '{}' body references unknown name '{}'",
                        entry.name, name
                    ))
                    .with_code(DiagnosticCode::UnresolvedType)
                    .with_label(DiagnosticLabel::new(
                        entry.span,
                        format!("'{}' is not defined in this scope", name),
                    )),
                );
            } else if resolve_type_name(&name).is_none()
                && rctx
                    .aliases
                    .lookup_declared(&name)
                    .is_some_and(|named| !named.is_pub)
            {
                diagnostics.push(
                    Diagnostic::error(format!(
                        "pub type alias '{}' names non-pub type alias '{}'; a pub alias \
                         must not depend on a name its importers cannot see — mark '{}' \
                         pub or make '{}' non-pub",
                        entry.name, name, name, entry.name
                    ))
                    .with_code(DiagnosticCode::NonPubAliasInPubAlias)
                    .with_label(DiagnosticLabel::new(
                        entry.span,
                        format!("'{}' is not pub", name),
                    )),
                );
            }
        }
    }

    // ── Case (b): param-bound check ───────────────────────────────────────────
    // Only `Type::Applied` positions (user-declared structures) are checked here.
    // Builtin container types (List, Set, Vector3, …) resolve to Type::List /
    // Type::Set / Type::Vector3 / etc., which are not `Type::Applied`, so their
    // inner dimension-slot bounds (e.g. the `Q: Dimension` slot inside
    // `Vector3<Q>`) are intentionally left to use-site enforcement where the
    // concrete type argument is known.  This is a narrower check than the
    // general case-(b) framing implies, but is sound: the concrete use-site
    // gate covers the builtin-container path.
    //
    // Build a HashSet<String> version of the alias's own param names for the
    // resolver context (which borrows a &HashSet<String>).
    let type_param_names_owned: HashSet<String> =
        entry.type_params.iter().map(|tp| tp.name.clone()).collect();

    // Resolve the alias body with params kept free as Type::TypeParam.
    // Use a throwaway diagnostics vec — case (a) already handles unknown names;
    // DimensionalOp bodies return None and skip this check entirely.
    let mut throwaway: Vec<Diagnostic> = Vec::new();
    let Some(body_ty) = resolve_type_expr(
        body,
        &rctx.with_plain_type_params(&type_param_names_owned),
        &mut throwaway,
    ) else {
        return; // body couldn't be reduced to a Type (e.g. DimensionalOp) — no bound check
    };

    // Walk Type::Applied nodes in the resolved body and check each TypeParam arg
    // against its target position's required bound.
    walk_type_for_applied(&body_ty, &mut |applied_name, args| {
        let target = match template_registry.get(applied_name) {
            Some(t) => t,
            None => return,
        };

        let ctor = TypeCtor {
            kind: TypeCtorKind::Structure,
            name: applied_name,
        };
        let Ok(sigma) = bind_type_args(
            TypeArity::Declared(&target.type_params),
            args.to_vec(),
            ctor,
            entry.span,
        ) else {
            // A wrong argument count is not this def-site check's to report:
            // use-site resolution reports it as the coded arity error
            // (resolve_entity_name_with_shadowing step 1, alias arm A2).
            return;
        };
        for (i, (arg, target_tp)) in sigma.args().iter().zip(&target.type_params).enumerate() {
            let Type::TypeParam(param_name) = arg else {
                continue; // non-TypeParam arg: handled at use-site, not def-site
            };

            // Gather this alias param's declared bound names.
            let declared_bound_names: Vec<String> = entry
                .type_params
                .iter()
                .find(|tp| &tp.name == param_name)
                .map(|tp| tp.bounds.iter().map(|b| b.trait_ref.name.clone()).collect())
                .unwrap_or_default();

            // For each bound required by the target's i-th type param, check that
            // the alias param's declared bounds satisfy it.
            for bound in &target_tp.bounds {
                let required = &bound.trait_ref.name;
                if !satisfies_trait_bound(&declared_bound_names, required, trait_registry) {
                    diagnostics.push(
                        Diagnostic::error(format!(
                            "type alias '{}': type parameter '{}' does not satisfy \
                             bound '{}' required by '{}'",
                            entry.name, param_name, required, applied_name,
                        ))
                        .with_code(DiagnosticCode::TypeArgBound)
                        .with_label(DiagnosticLabel::new(
                            entry.span,
                            format!(
                                "'{}' must satisfy '{}' (required by '{}' at position {})",
                                param_name,
                                required,
                                applied_name,
                                i + 1,
                            ),
                        )),
                    );
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parameterized_builtins::{PARAMETERIZED_BUILTIN_TYPES, ParamBuiltin, SlotKind};

    /// A module context over the given names, with no enum shadow.
    fn module_ctx<'a>(
        aliases: &'a TypeAliasRegistry,
        ctors: &'a TypeCtorTable,
        traits: &'a HashSet<String>,
    ) -> ResolutionCtx<'a> {
        ResolutionCtx::module(aliases, ctors, traits, &NO_SHADOW)
    }

    /// Minimal helper: build a Named TypeExpr with a synthetic zero span.
    fn named_type_expr(name: &str) -> reify_ast::TypeExpr {
        reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::Named {
                name: name.to_string(),
                type_args: vec![],
            },
            span: reify_core::SourceSpan::new(0, 0),
        }
    }

    // ── task 3974 ιₑ: defensive guards in `resolve_qualified_assoc_type` ──────
    // The lowering always produces a bare `Named` base with no type args, so the
    // two leading guards (non-`Named` base; `Named` base WITH type args) are
    // unreachable in practice. They emit a DEFINED `UnresolvedType` diagnostic
    // (rather than panicking) should a future grammar/lowering change produce
    // another shape. These tests pin that contract — a message/code regression or
    // a silent-`None` change would be caught here. (review suggestion 3)
    //
    // Both guards return before any registry access, so empty registries suffice.

    #[test]
    fn qualified_assoc_non_named_base_emits_unresolved_type() {
        // base is an integer literal, not a structure name.
        let base = reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::IntegerLiteral(3),
            span: reify_core::SourceSpan::new(0, 0),
        };
        let templates: HashMap<String, &TopologyTemplate> = HashMap::new();
        let traits: HashMap<String, &CompiledTrait> = HashMap::new();
        let type_params: HashSet<String> = HashSet::new();
        let mut diagnostics: Vec<Diagnostic> = Vec::new();

        let resolved = resolve_qualified_assoc_type(
            &base,
            None,
            "Material",
            reify_core::SourceSpan::new(0, 0),
            &templates,
            &traits,
            &ResolutionCtx::empty().with_plain_type_params(&type_params),
            &mut diagnostics,
        );

        assert_eq!(resolved, None, "a non-Named base must not resolve");
        assert_eq!(
            diagnostics.len(),
            1,
            "expected exactly one guard diagnostic; got: {:?}",
            diagnostics
        );
        assert_eq!(diagnostics[0].code, Some(DiagnosticCode::UnresolvedType));
        assert!(
            diagnostics[0].message.contains("must be a structure name"),
            "guard message should explain the base shape; got: {:?}",
            diagnostics[0].message
        );
    }

    // qualified_assoc_base_with_type_args_emits_unresolved_type was REMOVED in
    // task 4604 δ: the applied-base rejection is gone (PRD §4.3 / §0 reversal).
    // The new behaviour (Applied base reduces to a concrete type) is covered by
    // the integration test `applied_base_projection_reduces_to_concrete_type` in
    // crates/reify-compiler/tests/assoc_type_projection_reduction_tests.rs.

    #[test]
    fn resolve_type_name_recognises_money() {
        assert_eq!(
            resolve_type_name("Money"),
            Some(Type::Scalar {
                dimension: DimensionVector::MONEY
            })
        );
    }

    #[test]
    fn resolve_type_name_recognises_moment_of_inertia() {
        assert_eq!(
            resolve_type_name("MomentOfInertia"),
            Some(Type::Scalar {
                dimension: DimensionVector::MOMENT_OF_INERTIA
            })
        );
    }

    #[test]
    fn resolve_type_name_recognises_density_as_mass_density() {
        // User-facing "Density" resolves to the kg·m⁻³ mass-density singleton,
        // NOT to MAGNETIC_FLUX_DENSITY. The Rust constant is renamed to
        // MASS_DENSITY to make this distinction unambiguous at the source level.
        assert_eq!(
            resolve_type_name("Density"),
            Some(Type::Scalar {
                dimension: DimensionVector::MASS_DENSITY
            })
        );
        assert_ne!(
            resolve_type_name("Density"),
            Some(Type::Scalar {
                dimension: DimensionVector::MAGNETIC_FLUX_DENSITY
            })
        );
    }

    #[test]
    fn resolve_type_name_recognises_acceleration() {
        assert_eq!(
            resolve_type_name("Acceleration"),
            Some(Type::Scalar {
                dimension: DimensionVector::ACCELERATION
            })
        );
    }

    #[test]
    fn resolve_type_name_recognises_force_density() {
        assert_eq!(
            resolve_type_name("ForceDensity"),
            Some(Type::Scalar {
                dimension: DimensionVector::FORCE_DENSITY
            })
        );
    }

    #[test]
    fn resolve_dimension_type_recognises_money() {
        let te = named_type_expr("Money");
        let mut diagnostics = Vec::new();
        let result = resolve_dimension_type(&te, &mut diagnostics);
        assert_eq!(result, Some(DimensionVector::MONEY));
        assert!(
            diagnostics.is_empty(),
            "unexpected diagnostic: {:?}",
            diagnostics
        );
    }

    #[test]
    fn resolve_dimension_type_unknown_lists_money_in_error() {
        let te = named_type_expr("Foo");
        let mut diagnostics = Vec::new();
        let _ = resolve_dimension_type(&te, &mut diagnostics);
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains("Money"),
            "error message should list 'Money' in the expected list; got: {}",
            diagnostics[0].message
        );
    }

    /// Parity contract: `resolve_dimension_type` correctly maps every entry in
    /// `reify_types::NAMED_DIMENSIONS` and the special-cased `"Dimensionless"`.
    ///
    /// This test is written BEFORE the implementation is switched to use the shared table
    /// (step 4), so it serves as a regression-protection contract that will catch any
    /// silent divergence between the old match-arm implementation and the new table-driven
    /// one. It is expected to pass against both implementations.
    #[test]
    fn resolve_dimension_type_round_trips_all_named_dimensions() {
        for &(dim, name) in reify_core::NAMED_DIMENSIONS {
            let te = named_type_expr(name);
            let mut diagnostics = Vec::new();
            let result = resolve_dimension_type(&te, &mut diagnostics);
            assert_eq!(
                result,
                Some(dim),
                "resolve_dimension_type({:?}) should return Some({:?})",
                name,
                dim,
            );
            assert!(
                diagnostics.is_empty(),
                "resolve_dimension_type({:?}) should produce no diagnostics; got: {:?}",
                name,
                diagnostics,
            );
        }
        // Special-case fallback: "Dimensionless" is intentionally absent from NAMED_DIMENSIONS
        // but must still resolve to DimensionVector::DIMENSIONLESS.
        let te = named_type_expr("Dimensionless");
        let mut diagnostics = Vec::new();
        let result = resolve_dimension_type(&te, &mut diagnostics);
        assert_eq!(
            result,
            Some(DimensionVector::DIMENSIONLESS),
            "resolve_dimension_type(\"Dimensionless\") should return Some(DIMENSIONLESS)"
        );
        assert!(
            diagnostics.is_empty(),
            "resolve_dimension_type(\"Dimensionless\") should produce no diagnostics; got: {:?}",
            diagnostics,
        );
    }

    /// Parity contract: `resolve_type_name` correctly maps every entry in
    /// `reify_types::NAMED_DIMENSIONS` and the special-cased `"Dimensionless"`.
    ///
    /// This test is written BEFORE the implementation is switched to use the shared table
    /// (step 2), so it serves as a regression-protection contract that will catch any
    /// silent divergence between the old match-arm implementation and the new table-driven
    /// one. It is expected to pass against both implementations.
    #[test]
    fn resolve_type_name_round_trips_all_named_dimensions() {
        for &(dim, name) in reify_core::NAMED_DIMENSIONS {
            assert_eq!(
                resolve_type_name(name),
                Some(Type::Scalar { dimension: dim }),
                "resolve_type_name({:?}) should return Some(Type::Scalar {{ dimension: {:?} }})",
                name,
                dim,
            );
        }
        // Special-case fallback: "Dimensionless" is intentionally absent from NAMED_DIMENSIONS
        // but must still resolve to Type::Scalar { dimension: DIMENSIONLESS }.
        assert_eq!(
            resolve_type_name("Dimensionless"),
            Some(Type::Scalar {
                dimension: DimensionVector::DIMENSIONLESS
            }),
            "resolve_type_name(\"Dimensionless\") should return Some(Type::Scalar {{ dimension: DIMENSIONLESS }})"
        );
        // Negative case: an unknown name must return None (default arm does not over-match).
        assert_eq!(
            resolve_type_name("ThisIsNotADimension"),
            None,
            "resolve_type_name(\"ThisIsNotADimension\") should return None"
        );
    }

    #[test]
    fn solid_resolves_to_geometry() {
        assert_eq!(
            resolve_type_name("Solid"),
            Some(Type::Geometry),
            "\"Solid\" should resolve to Type::Geometry as a surface-syntax alias"
        );
    }

    #[test]
    fn geometry_resolves_to_geometry() {
        assert_eq!(
            resolve_type_name("Geometry"),
            Some(Type::Geometry),
            "\"Geometry\" should resolve to Type::Geometry as the canonical surface spelling"
        );
    }

    #[test]
    fn resolve_enum_type_returns_some_for_matching_name() {
        let enum_defs = EnumTable::all_nameable(vec![reify_ir::EnumDef {
            name: "Direction".to_string(),
            variants: vec!["In".into(), "Out".into()],
            doc: None,
            type_params: vec![],
            is_pub: true,
        }]);
        assert_eq!(
            resolve_enum_type("Direction", &enum_defs),
            Some(Type::Enum("Direction".to_string())),
        );
    }

    #[test]
    fn resolve_enum_type_returns_none_for_non_matching_name() {
        let enum_defs = EnumTable::all_nameable(vec![reify_ir::EnumDef {
            name: "Direction".to_string(),
            variants: vec!["In".into(), "Out".into()],
            doc: None,
            type_params: vec![],
            is_pub: true,
        }]);
        assert_eq!(resolve_enum_type("Missing", &enum_defs), None);
    }

    #[test]
    fn resolve_enum_type_returns_none_for_empty_slice() {
        assert_eq!(
            resolve_enum_type("Direction", &crate::type_resolution::EnumTable::default()),
            None
        );
    }

    /// Regression lock: the unknown-name diagnostic for `resolve_dimension_type` must expose
    /// every name from `reify_types::NAMED_DIMENSIONS` plus `"Dimensionless"` as a structured
    /// `candidates` field, with no extras or omissions.
    ///
    /// The `candidates` field is a machine-readable `Vec<String>` asserted via exact
    /// set-membership — decoupled from the human-readable prose. A future reword of the message
    /// (e.g. `"expected one of: A, B"` or `"valid names are A, B"`) cannot silently bypass this
    /// assertion because it no longer parses prose at all.
    ///
    /// The prose message wording is not part of this test's contract — the structured
    /// `candidates` field is.
    #[test]
    fn resolve_dimension_type_unknown_diagnostic_lists_all_named_dimensions() {
        let te = named_type_expr("Foo");
        let mut diagnostics = Vec::new();
        let _ = resolve_dimension_type(&te, &mut diagnostics);
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];

        // Structural assertion: the candidate set carries the names list as a
        // machine-readable Vec<String>, decoupled from the human-readable prose.
        let listed_names: std::collections::HashSet<&str> =
            diag.candidates.iter().map(String::as_str).collect();

        let expected_names: std::collections::HashSet<&str> = reify_core::NAMED_DIMENSIONS
            .iter()
            .map(|(_, n)| *n)
            .chain(std::iter::once("Dimensionless"))
            .collect();

        assert_eq!(
            listed_names, expected_names,
            "diagnostic.candidates does not exactly match NAMED_DIMENSIONS + Dimensionless"
        );
    }

    // ── Selector type-name resolution (task 4117 / β) ──────────────────────────

    /// `resolve_type_name("FaceSelector")` must return `Type::Selector(Face)`.
    ///
    /// RED until step-2 adds the arm.
    #[test]
    fn resolve_type_name_recognises_face_selector() {
        assert_eq!(
            resolve_type_name("FaceSelector"),
            Some(Type::Selector(reify_core::ty::SelectorKind::Face)),
            "\"FaceSelector\" should resolve to Type::Selector(Face)"
        );
    }

    /// `resolve_type_name("EdgeSelector")` must return `Type::Selector(Edge)`.
    ///
    /// RED until step-2 adds the arm.
    #[test]
    fn resolve_type_name_recognises_edge_selector() {
        assert_eq!(
            resolve_type_name("EdgeSelector"),
            Some(Type::Selector(reify_core::ty::SelectorKind::Edge)),
            "\"EdgeSelector\" should resolve to Type::Selector(Edge)"
        );
    }

    /// `resolve_type_name("BodySelector")` must return `Type::Selector(Body)`.
    ///
    /// RED until step-2 adds the arm.
    #[test]
    fn resolve_type_name_recognises_body_selector() {
        assert_eq!(
            resolve_type_name("BodySelector"),
            Some(Type::Selector(reify_core::ty::SelectorKind::Body)),
            "\"BodySelector\" should resolve to Type::Selector(Body)"
        );
    }

    /// `resolve_type_name("VertexSelector")` must return `Type::Selector(Vertex)`
    /// so that `param target : VertexSelector` annotations type-check correctly
    /// (task 4368).
    ///
    /// RED until step-10 adds the arm to the named-type resolver.
    #[test]
    fn resolve_type_name_recognises_vertex_selector() {
        assert_eq!(
            resolve_type_name("VertexSelector"),
            Some(Type::Selector(reify_core::ty::SelectorKind::Vertex)),
            "\"VertexSelector\" should resolve to Type::Selector(Vertex)"
        );
    }

    // ── Datum-receiver type names (task 4382 / β; see esc-4382-157) ───────────
    //
    // β owns `Direction`; Axis/Plane/Frame are the foundational datum-receiver
    // vocabulary so default-less params (`param a : Axis`) type-check without a
    // value constructor. RED until step-6 adds the arms (all return None today).

    /// `resolve_type_name("Direction")` must return `Type::Direction`.
    #[test]
    fn resolve_type_name_recognises_direction() {
        assert_eq!(
            resolve_type_name("Direction"),
            Some(Type::Direction),
            "\"Direction\" should resolve to Type::Direction"
        );
    }

    /// `resolve_type_name("Axis")` must return `Type::Axis`.
    #[test]
    fn resolve_type_name_recognises_axis() {
        assert_eq!(
            resolve_type_name("Axis"),
            Some(Type::Axis),
            "\"Axis\" should resolve to Type::Axis"
        );
    }

    /// `resolve_type_name("Plane")` must return `Type::Plane`.
    #[test]
    fn resolve_type_name_recognises_plane() {
        assert_eq!(
            resolve_type_name("Plane"),
            Some(Type::Plane),
            "\"Plane\" should resolve to Type::Plane"
        );
    }

    /// `resolve_type_name("Frame")` must return `Type::Frame(3)`.
    #[test]
    fn resolve_type_name_recognises_frame() {
        assert_eq!(
            resolve_type_name("Frame"),
            Some(Type::Frame(3)),
            "\"Frame\" should resolve to Type::Frame(3)"
        );
    }

    /// `resolve_type_name("Relation")` must return `Type::Relation`
    /// (geometric-relations γ, task 4383): the `Relation` directive type name
    /// resolves so `fn ... -> Relation` and `param r : Relation` type-check.
    /// RED until step-2 adds the arm.
    #[test]
    fn resolve_type_name_recognises_relation() {
        assert_eq!(
            resolve_type_name("Relation"),
            Some(Type::Relation),
            "\"Relation\" should resolve to Type::Relation"
        );
    }

    /// `resolve_type_with_aliases` must inherit the builtin selector arms so that
    /// param-annotation resolution (which calls this function) resolves selector
    /// type names without an alias entry.
    ///
    /// RED until step-2 adds the arm to `resolve_type_name`.
    #[test]
    fn resolve_type_with_aliases_inherits_face_selector() {
        let reg = TypeAliasRegistry::new();
        let result = resolve_type_with_aliases(
            "FaceSelector",
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
        );
        assert_eq!(
            result,
            Some(Type::Selector(reify_core::ty::SelectorKind::Face)),
            "resolve_type_with_aliases(\"FaceSelector\", …) should return Type::Selector(Face)"
        );
    }

    /// `resolve_type_with_aliases` must inherit the Edge selector arm from the
    /// builtin resolver so param-annotation resolution works for EdgeSelector.
    #[test]
    fn resolve_type_with_aliases_inherits_edge_selector() {
        let reg = TypeAliasRegistry::new();
        let result = resolve_type_with_aliases(
            "EdgeSelector",
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
        );
        assert_eq!(
            result,
            Some(Type::Selector(reify_core::ty::SelectorKind::Edge)),
            "resolve_type_with_aliases(\"EdgeSelector\", …) should return Type::Selector(Edge)"
        );
    }

    /// `resolve_type_with_aliases` must inherit the Body selector arm from the
    /// builtin resolver so param-annotation resolution works for BodySelector.
    #[test]
    fn resolve_type_with_aliases_inherits_body_selector() {
        let reg = TypeAliasRegistry::new();
        let result = resolve_type_with_aliases(
            "BodySelector",
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
        );
        assert_eq!(
            result,
            Some(Type::Selector(reify_core::ty::SelectorKind::Body)),
            "resolve_type_with_aliases(\"BodySelector\", …) should return Type::Selector(Body)"
        );
    }

    // ── task 5892: builtin-shadows-alias resolution precedence ───────────────
    //
    // No existing test in the repo pins that a NAMED_DIMENSIONS builtin
    // resolves BEFORE the alias registry. The nearest candidates
    // (physical_constants_tests.rs, reserved_name_lint_tests.rs,
    // ports_stdlib_compile.rs) all pass under either resolution order because
    // the real stdlib alias `pub type Velocity = Length / Time`
    // (`crates/reify-compiler/stdlib/units.ri`) resolves to a `DimensionVector`
    // bit-identical to the `Velocity` builtin (`DimensionVector::VELOCITY`,
    // registered in `reify_core::NAMED_DIMENSIONS`) — both branches agree
    // today. `one_entry_alias_registry` below registers `"Velocity"` against a
    // deliberately WRONG dimension (`MASS`, kg) so the two branches diverge
    // observably, making the precedence claim testable.

    /// Build a one-entry `TypeAliasRegistry` mapping `name` to
    /// `Type::Scalar { dimension: dim }`. `seeded == true` registers via
    /// `register_as_prelude_seed` (mirroring how the real stdlib `Velocity`
    /// alias arrives in production — prelude-seeded, see
    /// `compile_builder/aliases_phase.rs`); `seeded == false` uses plain
    /// `register`. Shared by the task #5892 regression tests below: both the
    /// `"Velocity"` fixture (deliberately WRONG dimension, so builtin-vs-alias
    /// divergence is observable — see section comment above) and the `"Foo"`
    /// (non-builtin, negative-control) fixture.
    ///
    /// Panics if `name` is already registered in a fresh registry, or if the
    /// entry just inserted doesn't read back holding `dim` — either would let
    /// a caller's precedence assertion pass while pinning nothing.
    fn one_entry_alias_registry(name: &str, dim: DimensionVector, seeded: bool) -> TypeAliasRegistry {
        let mut reg = TypeAliasRegistry::new();
        let entry = TypeAliasEntry {
            name: name.to_string(),
            resolved_type: Some(Type::Scalar { dimension: dim }),
            type_params: vec![],
            type_expr: None,
            body_scope: None,
            is_pub: true,
            span: reify_core::SourceSpan::new(0, 0),
            content_hash: reify_core::ContentHash::of_str(name),
        };
        if seeded {
            reg.register_as_prelude_seed(entry)
        } else {
            reg.register(entry)
        }
        .unwrap_or_else(|_| panic!("fresh registry: {name:?} must not already be registered"));

        assert_eq!(
            reg.lookup(name).and_then(|e| e.resolved_type.clone()),
            Some(Type::Scalar { dimension: dim }),
            "fixture bug: the alias registry entry for {name:?} must be \
             present and hold dimension {dim:?}, or a caller's precedence \
             assertion would pin nothing"
        );
        reg
    }

    /// `register_as_prelude_seed` and plain `register` differ only in
    /// `seeded_names` bookkeeping, which is read solely by `iter()` and
    /// `into_compiled()` — never by `lookup()` (see `TypeAliasRegistry`'s own
    /// field doc above). Neither precedence test below calls
    /// `iter()`/`into_compiled()`, so they fix `seeded = true` (the
    /// production-realistic path) rather than looping both; this test pins,
    /// once, that the choice doesn't matter to `lookup()`. Task #5892.
    #[test]
    fn prelude_seeding_does_not_affect_alias_registry_lookup() {
        let seeded = one_entry_alias_registry("Velocity", DimensionVector::MASS, true);
        let plain = one_entry_alias_registry("Velocity", DimensionVector::MASS, false);
        assert_eq!(
            seeded.lookup("Velocity").and_then(|e| e.resolved_type.clone()),
            plain.lookup("Velocity").and_then(|e| e.resolved_type.clone()),
            "register_as_prelude_seed and register must produce identical \
             lookup() results for the same entry"
        );
    }

    /// Regression oracle for the builtin-before-alias half of the precedence
    /// documented on `resolve_type_with_aliases`'s own doc comment: "Falls
    /// through: builtins → type params → alias registry → structure names →
    /// trait names." Pins that a `reify_core::NAMED_DIMENSIONS` builtin
    /// (`"Velocity"`, i.e. `DimensionVector::VELOCITY`) resolves BEFORE an
    /// alias registry entry of the same name — and, as a negative control,
    /// that a non-builtin alias name still resolves FROM the registry (so a
    /// regression that broke the alias-registry fallback arm entirely
    /// couldn't leave this test green for the wrong reason). Task #5892.
    #[test]
    fn builtin_dimension_shadows_same_named_alias_with_different_dimension() {
        let reg = one_entry_alias_registry("Velocity", DimensionVector::MASS, true);
        let result = resolve_type_with_aliases(
            "Velocity",
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
        );
        assert_eq!(
            result,
            Some(Type::Scalar {
                dimension: DimensionVector::VELOCITY
            }),
            "resolve_type_with_aliases must resolve the NAMED_DIMENSIONS \
             builtin \"Velocity\" BEFORE consulting the alias registry, per \
             the precedence documented on resolve_type_with_aliases's own \
             doc comment (\"builtins → type params → alias registry → …\"); \
             got: {result:?} (the alias registry entry says MASS)"
        );

        // Negative control (see doc comment above).
        let non_builtin_reg = one_entry_alias_registry("Foo", DimensionVector::MASS, true);
        let non_builtin_result = resolve_type_with_aliases(
            "Foo",
            &module_ctx(&non_builtin_reg, &TypeCtorTable::default(), &HashSet::new()),
        );
        assert_eq!(
            non_builtin_result,
            Some(Type::Scalar {
                dimension: DimensionVector::MASS
            }),
            "resolve_type_with_aliases must resolve a non-builtin alias name \
             (\"Foo\") FROM the alias registry; got: {non_builtin_result:?}"
        );
    }

    /// Regression oracle for the builtin-before-alias half of the same
    /// precedence contract, but for the DIMENSION-ALGEBRA entry point:
    /// `resolve_type_alias_expr_to_dimension` — the path `Scalar<Velocity>`
    /// port fields actually traverse (see ports_mechanical.ri /
    /// ports_stdlib_compile.rs). `resolve_dimension_type` scans
    /// `reify_core::NAMED_DIMENSIONS` so `"Velocity"` (i.e.
    /// `DimensionVector::VELOCITY`) is found there first, before the `Named`
    /// arm's `alias_registry.lookup` fallback — plus the same negative
    /// control as the sibling test above. Task #5892.
    #[test]
    fn builtin_dimension_shadows_same_named_alias_in_dimension_resolution() {
        let reg = one_entry_alias_registry("Velocity", DimensionVector::MASS, true);
        let expr = named_type_expr("Velocity");
        let mut diags: Vec<Diagnostic> = Vec::new();
        let dim = resolve_type_alias_expr_to_dimension(&expr, &reg, None, &mut diags);

        assert_eq!(
            dim,
            Some(DimensionVector::VELOCITY),
            "resolve_type_alias_expr_to_dimension must resolve the \
             NAMED_DIMENSIONS builtin \"Velocity\" (via resolve_dimension_type) \
             BEFORE consulting the alias registry; got: {dim:?} (the alias \
             registry entry says MASS)"
        );
        assert!(
            diags.is_empty(),
            "resolve_type_alias_expr_to_dimension must return via the \
             builtin hit before reaching the \"cannot resolve … to a \
             dimension type\" diagnostic; got: {diags:?}"
        );

        // Negative control (see doc comment above).
        let non_builtin_reg = one_entry_alias_registry("Foo", DimensionVector::MASS, true);
        let non_builtin_expr = named_type_expr("Foo");
        let mut non_builtin_diags: Vec<Diagnostic> = Vec::new();
        let non_builtin_dim = resolve_type_alias_expr_to_dimension(
            &non_builtin_expr,
            &non_builtin_reg,
            None,
            &mut non_builtin_diags,
        );
        assert_eq!(
            non_builtin_dim,
            Some(DimensionVector::MASS),
            "resolve_type_alias_expr_to_dimension must resolve a non-builtin \
             alias name (\"Foo\") FROM the alias registry; got: \
             {non_builtin_dim:?}"
        );
    }

    // ── AnySelector type-name resolution (task 4369 / A2) ────────────────────
    //
    // The bare `Selector` spelling (no kind qualifier) must resolve to
    // `Type::AnySelector` so that param annotations like `target : Selector`
    // accept any concrete selector kind at the type-compat level.
    //
    // Tests (a) and (b) are RED until step-2 adds the resolver arm.
    // Test (c) is GREEN from pre-1's Display arm (documents the
    // resolver<->Display round-trip contract).

    /// (a) `resolve_type_name("Selector")` must return `Type::AnySelector`.
    ///
    /// RED until step-2 adds `"Selector" => Some(Type::AnySelector)` to
    /// `resolve_type_name`.
    #[test]
    fn resolve_type_name_recognises_any_selector() {
        assert_eq!(
            resolve_type_name("Selector"),
            Some(Type::AnySelector),
            "\"Selector\" should resolve to Type::AnySelector"
        );
    }

    /// (b) `resolve_type_with_aliases("Selector", …)` must return
    /// `Type::AnySelector` — it inherits the builtin arm automatically.
    ///
    /// RED until step-2 adds the arm to `resolve_type_name`.
    #[test]
    fn resolve_type_with_aliases_inherits_any_selector() {
        let reg = TypeAliasRegistry::new();
        let result = resolve_type_with_aliases(
            "Selector",
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
        );
        assert_eq!(
            result,
            Some(Type::AnySelector),
            "resolve_type_with_aliases(\"Selector\", …) should return Type::AnySelector"
        );
    }

    /// (c) Display round-trip: `Type::AnySelector` formats as `"Selector"`,
    /// which is the same spelling the resolver accepts (task 4369/A2 §11.1).
    ///
    /// GREEN from pre-1's Display arm.
    #[test]
    fn any_selector_display_matches_resolver_spelling() {
        assert_eq!(
            format!("{}", Type::AnySelector),
            "Selector",
            "Type::AnySelector should display as \"Selector\" to match the resolver spelling"
        );
    }

    // ── Transform3 type-name resolution (task 4577 / step-1 RED) ─────────────
    //
    // `Type::Transform(3)` is the landed rigid-pose substrate (rotation +
    // translation) — see crates/reify-core/src/ty.rs:305/462.  Its Display is
    // "Transform3", but no resolver arm exists yet (verified: grep of
    // reify-compiler/src has 0 hits for "Transform3" before this step).
    //
    // Test (a) is RED until step-2 adds `"Transform3" => Some(Type::Transform(3))`
    // to resolve_type_name.  Test (b) mirrors the AnySelector pattern and verifies
    // that resolve_type_with_aliases inherits the arm automatically.  Test (c)
    // is a Display round-trip that is GREEN from the existing Display arm in ty.rs.

    /// (a) `resolve_type_name("Transform3")` must return `Some(Type::Transform(3))`.
    ///
    /// RED until step-2 adds the arm to `resolve_type_name`.
    #[test]
    fn resolve_type_name_recognises_transform3() {
        assert_eq!(
            resolve_type_name("Transform3"),
            Some(Type::Transform(3)),
            "\"Transform3\" should resolve to Type::Transform(3)"
        );
    }

    /// (b) `resolve_type_with_aliases("Transform3", …)` must inherit the builtin
    /// arm so that `param : Transform3` and `pub type Pose3 = Transform3`
    /// annotations resolve.
    ///
    /// RED until step-2 adds the arm to `resolve_type_name`.
    #[test]
    fn resolve_type_with_aliases_inherits_transform3() {
        let reg = TypeAliasRegistry::new();
        let result = resolve_type_with_aliases(
            "Transform3",
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
        );
        assert_eq!(
            result,
            Some(Type::Transform(3)),
            "resolve_type_with_aliases(\"Transform3\", …) should return Type::Transform(3)"
        );
    }

    /// (c) Display round-trip: `Type::Transform(3)` formats as `"Transform3"`,
    /// which is the same spelling the resolver accepts (task 4577).
    ///
    /// GREEN from the existing Display arm in ty.rs:462.
    #[test]
    fn transform3_display_matches_resolver_spelling() {
        assert_eq!(
            format!("{}", Type::Transform(3)),
            "Transform3",
            "Type::Transform(3) should display as \"Transform3\" to match the resolver spelling"
        );
    }

    // ── Orientation type-name resolution (task 6384) ─────────────────────────
    //
    // Two facts about `resolve_type_name`'s `"Orientation" | "Orientation3"`
    // arm that the tests below cannot state themselves. Everything else about
    // the arm is in the test names and assertion messages.
    //
    // 1. WHY THE DEFECT WAS SILENT, and so why the integration companions in
    //    `standard_joint_library_tests.rs` use a positive/mutation oracle
    //    rather than zero-diagnostics: an unresolved bare name returns None
    //    from `resolve_type_expr` WITHOUT a diagnostic → the joint
    //    DOF type becomes `Type::Error` → the §7.1 verdict gate in
    //    `joint_self_check::joint_dof_diagnostics` reads that as
    //    already-diagnosed and emits nothing (anti-cascade). So an
    //    `Orientation` DOF was byte-identical in output to a `Blorp` one, and
    //    `stdlib/joints.ri`'s `with orientation: Orientation` silently disabled
    //    the self-check for every orientation-bearing joint.
    //
    // 2. THE TRADE THIS ARM ACCEPTS. Like every builtin arm it SHADOWS a
    //    same-named alias, structure def and enum: the declaration keeps
    //    compiling but every annotation naming it changes meaning, silently at
    //    the USE site. Accepted because nothing in any tracked .ri file binds
    //    either spelling and the surface is load-bearing (without it the joint
    //    DOF self-check cannot run at all); the residual exposure is
    //    out-of-repo models, bounded by `compile_builder::reserved_name_lint`,
    //    whose predicate is `resolve_type_name(name).is_some()` — so this arm
    //    also WIDENED that lint onto those three declaration forms. The
    //    use-site half is pinned below
    //    (`builtin_orientation_shadows_same_named_alias_and_structure`); the
    //    declaration-site half and end-to-end annotation coverage are pinned
    //    in `tests/harness_modules_ports/reserved_name_lint_tests.rs`. Both
    //    halves are pinned, being a behaviour change rather than an accident.
    //
    // Arity: bare `Orientation` takes 3 per the `"Frame" => Type::Frame(3)`
    // precedent. Parameterised `Orientation<N>` is not DISTINGUISHED — the
    // argument is discarded and any N yields `Type::Orientation(3)`, the
    // pre-existing behaviour of every non-`is_parameterized_builtin_name` name
    // (`Frame<7>`, `Transform3<9>`), which matters here because the language
    // spec and stdlib reference both spell this type `Orientation<3>`.

    /// (a) The direct unit lock on the arm; the integration companions in
    /// `standard_joint_library_tests.rs` reach it only through a whole compile.
    #[test]
    fn resolve_type_name_recognises_orientation() {
        assert_eq!(
            resolve_type_name("Orientation"),
            Some(Type::Orientation(3)),
            "\"Orientation\" should resolve to Type::Orientation(3)"
        );
    }

    /// (b) The alias-aware entry point must inherit the builtin arm, so
    /// annotations resolve with no registry entry.
    #[test]
    fn resolve_type_with_aliases_inherits_orientation() {
        let reg = TypeAliasRegistry::new();
        let result = resolve_type_with_aliases(
            "Orientation",
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
        );
        assert_eq!(
            result,
            Some(Type::Orientation(3)),
            "resolve_type_with_aliases(\"Orientation\", …) should return Type::Orientation(3)"
        );
    }

    /// (c) A name copied out of a compiler message must resolve — the
    /// Display/resolver round-trip convention task 4577 pinned for Transform3
    /// (`transform3_display_matches_resolver_spelling`), and the only reason
    /// the arm carries the `Orientation3` spelling at all.
    #[test]
    fn orientation3_display_matches_resolver_spelling() {
        assert_eq!(
            format!("{}", Type::Orientation(3)),
            "Orientation3",
            "Type::Orientation(3) should display as \"Orientation3\""
        );
        assert_eq!(
            resolve_type_name("Orientation3"),
            Some(Type::Orientation(3)),
            "the resolver must accept the Display spelling \"Orientation3\" so the \
             Display/resolver round-trip holds"
        );
    }

    /// (d) The use-site half of trade 2 above; the declaration-site half is in
    /// `tests/harness_modules_ports/reserved_name_lint_tests.rs`. Same shape
    /// as `builtin_dimension_shadows_same_named_alias_with_different_dimension`
    /// (task #5892).
    #[test]
    fn builtin_orientation_shadows_same_named_alias_and_structure() {
        for spelling in ["Orientation", "Orientation3"] {
            let reg = one_entry_alias_registry(spelling, DimensionVector::MASS, true);
            let structure_names = TypeCtorTable::of_structure_names([spelling]);
            let result = resolve_type_with_aliases(
                spelling,
                &module_ctx(&reg, &structure_names, &HashSet::new()),
            );
            assert_eq!(
                result,
                Some(Type::Orientation(3)),
                "the builtin {spelling:?} arm must win over BOTH a same-named \
                 alias-registry entry (which says MASS) and a same-named \
                 structure def, per the precedence documented on \
                 resolve_type_with_aliases; got: {result:?}"
            );
        }

        // Negative control 1: a name with no builtin arm still resolves from
        // the alias registry.
        let rotor_alias = one_entry_alias_registry("Rotor", DimensionVector::MASS, true);
        let from_alias = resolve_type_with_aliases(
            "Rotor",
            &module_ctx(&rotor_alias, &TypeCtorTable::default(), &HashSet::new()),
        );
        assert_eq!(
            from_alias,
            Some(Type::Scalar {
                dimension: DimensionVector::MASS
            }),
            "a non-builtin name must still resolve FROM the alias registry; \
             got: {from_alias:?}"
        );

        // Negative control 2: a name with no builtin arm and no alias entry
        // still resolves from the structure-name arm.
        let rotor_structs = TypeCtorTable::of_structure_names(["Rotor"]);
        let from_struct = resolve_type_with_aliases(
            "Rotor",
            &module_ctx(&TypeAliasRegistry::new(), &rotor_structs, &HashSet::new()),
        );
        assert_eq!(
            from_struct,
            Some(Type::StructureRef("Rotor".to_string())),
            "a non-builtin name must still resolve FROM the structure-name arm; \
             got: {from_struct:?}"
        );
    }

    // ── Keyed<T> parameterized resolution (step-3 RED / task 3930 β) ──────────
    // `Keyed<Vent>` must resolve to the keyed-collection kind, distinct from the
    // `Map`/`List` resolutions of the same arg. Mirrors the List/Map resolver arms.

    #[test]
    fn resolve_parameterized_builtin_type_resolves_keyed_distinct_from_map_list() {
        let reg = TypeAliasRegistry::new();
        let structure_names = TypeCtorTable::of_structure_names(["Vent"]);
        let trait_names = HashSet::new();
        let args = [named_type_expr("Vent")];

        // Keyed<Vent> → Type::Keyed(StructureRef(Vent)), no diagnostics.
        let mut diags = Vec::new();
        let keyed = resolve_parameterized_builtin_type(
            "Keyed",
            &args,
            &module_ctx(&reg, &structure_names, &trait_names),
            None,
            &mut diags,
            SourceSpan::new(0, 0),
        );
        assert_eq!(
            keyed,
            Some(Type::Keyed(Box::new(Type::StructureRef("Vent".into())))),
            "Keyed<Vent> should resolve to the keyed-collection kind",
        );
        assert!(diags.is_empty(), "no diagnostics expected; got {:?}", diags);

        // List<Vent> resolves to the list kind — distinct from Keyed.
        let mut list_diags = Vec::new();
        let list = resolve_parameterized_builtin_type(
            "List",
            &args,
            &module_ctx(&reg, &structure_names, &trait_names),
            None,
            &mut list_diags,
            SourceSpan::new(0, 0),
        );
        assert_eq!(
            list,
            Some(Type::List(Box::new(Type::StructureRef("Vent".into())))),
        );
        assert_ne!(keyed, list, "Keyed<Vent> must be distinct from List<Vent>");

        // Distinct from a Map kind as well.
        assert_ne!(
            keyed,
            Some(Type::Map(
                Box::new(Type::String),
                Box::new(Type::StructureRef("Vent".into())),
            )),
        );
    }

    #[test]
    fn resolve_parameterized_builtin_type_in_alias_body_resolves_keyed_distinct_from_list() {
        let reg = TypeAliasRegistry::new();
        // No use site here, so no entity names are in scope — the same empty
        // bundle the alias-DFS pre-pass passes. The inner type arg is supplied
        // through the alias body's binding instead, which is exactly what the
        // alias-body path exists to exercise: `Keyed<T>` with `T := Vent`.
        let no_entities = HashSet::new();
        let no_ctors = TypeCtorTable::default();
        let use_site = module_ctx(&reg, &no_ctors, &no_entities);
        let mut subst = HashMap::new();
        subst.insert("T".to_string(), Type::StructureRef("Vent".into()));
        let args = [named_type_expr("T")];
        let alias_body = AliasBodySubst {
            sigma: &subst,
            depth: 0,
            use_span: SourceSpan::empty(0),
        };

        let mut diags = Vec::new();
        let keyed = resolve_parameterized_builtin_type(
            "Keyed",
            &args,
            &use_site,
            Some(alias_body),
            &mut diags,
            SourceSpan::new(0, 0),
        );
        assert_eq!(
            keyed,
            Some(Type::Keyed(Box::new(Type::StructureRef("Vent".into())))),
            "Keyed<T>[T:=Vent] (alias-body path) should resolve to the keyed-collection kind",
        );
        assert!(diags.is_empty(), "no diagnostics expected; got {:?}", diags);

        let mut list_diags = Vec::new();
        let list = resolve_parameterized_builtin_type(
            "List",
            &args,
            &use_site,
            Some(alias_body),
            &mut list_diags,
            SourceSpan::new(0, 0),
        );
        assert_eq!(
            list,
            Some(Type::List(Box::new(Type::StructureRef("Vent".into())))),
        );
        assert_ne!(
            keyed, list,
            "Keyed<Vent> must be distinct from List<Vent> (alias-body path)",
        );
    }

    // ── task 8903 (S8-ο): one table-driven resolver for both paths ────────────

    /// An integer-literal type argument with a synthetic zero span.
    fn int_literal_type_expr(n: u32) -> reify_ast::TypeExpr {
        reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::IntegerLiteral(n),
            span: reify_core::SourceSpan::new(0, 0),
        }
    }

    /// One argument per slot of `row`: an integer literal for an IntLiteral
    /// slot, `dimension` for a Dimension slot and `full_type` for the others.
    fn args_for_row(
        row: &ParamBuiltin,
        full_type: &str,
        dimension: &str,
    ) -> Vec<reify_ast::TypeExpr> {
        row.slots
            .iter()
            .map(|kind| match kind {
                SlotKind::IntLiteral(_) => int_literal_type_expr(3),
                SlotKind::Type | SlotKind::TypeWithoutDimParams => named_type_expr(full_type),
                SlotKind::Dimension => named_type_expr(dimension),
            })
            .collect()
    }

    /// Every row resolves its concrete spelling at the use site to what its
    /// alias-body spelling (each non-literal slot a param bound in sigma to the
    /// concrete arg's type) resolves to: a row that works on one path only reds.
    #[test]
    fn every_parameterized_builtin_row_resolves_alike_at_use_site_and_in_alias_body() {
        let reg = TypeAliasRegistry::new();
        let no_names = HashSet::new();
        let no_ctors = TypeCtorTable::default();
        let rctx = module_ctx(&reg, &no_ctors, &no_names);
        for row in PARAMETERIZED_BUILTIN_TYPES {
            let concrete = args_for_row(row, "Real", "Length");
            let mut diags = Vec::new();
            let at_use_site = resolve_parameterized_builtin_type(
                row.name,
                &concrete,
                &rctx,
                None,
                &mut diags,
                SourceSpan::new(0, 0),
            );

            let mut sigma = HashMap::new();
            let body_args: Vec<_> = concrete
                .iter()
                .enumerate()
                .map(|(i, arg)| {
                    if matches!(arg.kind, reify_ast::TypeExprKind::IntegerLiteral(_)) {
                        return arg.clone();
                    }
                    let param = format!("P{i}");
                    let bound = resolve_type_expr(arg, &rctx, &mut diags)
                        .unwrap_or_else(|| panic!("`{}` slot {i}: {arg} must resolve", row.name));
                    sigma.insert(param.clone(), bound);
                    named_type_expr(&param)
                })
                .collect();
            let subst = AliasBodySubst {
                sigma: &sigma,
                depth: 0,
                use_span: SourceSpan::empty(0),
            };
            let in_alias_body = resolve_parameterized_builtin_type(
                row.name,
                &body_args,
                &rctx,
                Some(subst),
                &mut diags,
                SourceSpan::new(0, 0),
            );

            assert!(
                at_use_site.is_some(),
                "`{}` must resolve at the use site",
                row.name
            );
            assert_eq!(
                at_use_site, in_alias_body,
                "`{}`: the two paths disagree",
                row.name
            );
            assert!(
                diags.is_empty(),
                "`{}`: no diagnostics expected, got {diags:?}",
                row.name
            );
        }
    }

    /// In an alias body, a Dimension slot whose arg the alias binds to a use-site
    /// type param classifies that param as the direct spelling does; a name the
    /// alias does not bind is never read as a use-site param.
    #[test]
    fn alias_body_dimension_slot_classifies_a_bound_type_param() {
        let reg = TypeAliasRegistry::new();
        let no_names = HashSet::new();
        let type_params: HashSet<String> = ["L".to_string(), "T".to_string()].into();
        let dim_params: HashSet<String> = ["L".to_string()].into();
        let no_ctors = TypeCtorTable::default();
        let rctx =
            module_ctx(&reg, &no_ctors, &no_names).with_type_params(&type_params, &dim_params);
        let use_span = SourceSpan::new(40, 44);
        let dimension_rows = PARAMETERIZED_BUILTIN_TYPES
            .iter()
            .filter(|row| row.slots.contains(&SlotKind::Dimension));
        for row in dimension_rows {
            let mut use_site_diags = Vec::new();
            let direct = resolve_parameterized_builtin_type(
                row.name,
                &args_for_row(row, "Real", "L"),
                &rctx,
                None,
                &mut use_site_diags,
                SourceSpan::new(0, 0),
            );
            assert!(
                use_site_diags.is_empty(),
                "`{}<L>`: {use_site_diags:?}",
                row.name
            );
            let body_args = args_for_row(row, "Real", "Q");
            let in_body = |sigma: &HashMap<String, Type>, args: &[reify_ast::TypeExpr]| {
                let mut diags = Vec::new();
                let subst = AliasBodySubst {
                    sigma,
                    depth: 0,
                    use_span,
                };
                let ty = resolve_parameterized_builtin_type(
                    row.name,
                    args,
                    &rctx,
                    Some(subst),
                    &mut diags,
                    SourceSpan::new(0, 0),
                );
                (ty, diags)
            };

            // Bound to the dimension-kinded L: the ScalarParam form.
            let sigma = HashMap::from([("Q".to_string(), Type::TypeParam("L".to_string()))]);
            let (ty, diags) = in_body(&sigma, &body_args);
            assert_eq!(
                ty, direct,
                "`{}`: Q := L must resolve like `{}<L>`",
                row.name, row.name
            );
            assert!(
                diags.is_empty(),
                "`{}`: Q := L must be clean, got {diags:?}",
                row.name
            );

            // Bound to L's ScalarParam form, as an outer alias that passed L
            // through its own dimension slot binds it: the same ScalarParam form.
            let sigma = HashMap::from([("Q".to_string(), Type::ScalarParam("L".to_string()))]);
            let (ty, diags) = in_body(&sigma, &body_args);
            assert_eq!(
                ty, direct,
                "`{}`: Q := ScalarParam(L) must resolve like `{}<L>`",
                row.name, row.name
            );
            assert!(
                diags.is_empty(),
                "`{}`: Q := ScalarParam(L) must be clean, got {diags:?}",
                row.name
            );

            // Bound to the plain T: one DimParamKind naming T, at the use site.
            let sigma = HashMap::from([("Q".to_string(), Type::TypeParam("T".to_string()))]);
            let (ty, diags) = in_body(&sigma, &body_args);
            assert_eq!(ty, Some(Type::Error), "`{}`: Q := T must poison", row.name);
            assert_eq!(
                diags.len(),
                1,
                "`{}`: one diagnostic expected, got {diags:?}",
                row.name
            );
            assert_eq!(diags[0].code, Some(DiagnosticCode::DimParamKind));
            assert!(
                diags[0].message.contains("'T'"),
                "got {:?}",
                diags[0].message
            );
            assert_eq!(
                diags[0].labels[0].span, use_span,
                "`{}`: label at the use site",
                row.name
            );

            // Hygiene: the body's own unbound `L` is not the use site's `L`.
            let (ty, diags) = in_body(&HashMap::new(), &args_for_row(row, "Real", "L"));
            assert_ne!(
                ty, direct,
                "`{}`: the body captured the use site's `L`",
                row.name
            );
            assert!(
                !diags.is_empty(),
                "`{}`: an unbound body name must error",
                row.name
            );
        }
    }

    /// The one alias-to-dimension resolver reads a dimension bound in sigma.
    #[test]
    fn resolve_type_alias_expr_to_dimension_reads_the_alias_body_binding() {
        let reg = TypeAliasRegistry::new();
        let q_per_time = reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::DimensionalOp {
                op: reify_ast::DimOp::Div,
                left: Box::new(named_type_expr("Q")),
                right: Box::new(named_type_expr("Time")),
            },
            span: reify_core::SourceSpan::new(0, 0),
        };
        let sigma = HashMap::from([(
            "Q".to_string(),
            Type::Scalar {
                dimension: DimensionVector::LENGTH,
            },
        )]);

        let mut diags = Vec::new();
        let bound =
            resolve_type_alias_expr_to_dimension(&q_per_time, &reg, Some(&sigma), &mut diags);
        assert_eq!(
            bound,
            Some(DimensionVector::LENGTH.div(&DimensionVector::TIME))
        );
        assert!(diags.is_empty(), "no diagnostics expected, got {diags:?}");

        let mut diags = Vec::new();
        let unbound = resolve_type_alias_expr_to_dimension(&q_per_time, &reg, None, &mut diags);
        assert_eq!(unbound, None);
        assert!(
            diags
                .iter()
                .any(|d| d.message.contains("cannot resolve 'Q'")),
            "expected the unresolved-dimension error, got {diags:?}"
        );
    }

    // Type resolution is position-blind BY DESIGN: `Keyed<T>` resolves to a
    // well-formed `Type::Keyed` regardless of whether it appears in a `sub`
    // position (its only intended use) or a value position such as
    // `param x : Keyed<Vent>`. The resolver therefore emits NO diagnostic for the
    // latter — the value-position guard is LAYERED ABOVE the resolver, at param/let
    // cell construction (crates/reify-compiler/src/entity.rs, task 3931 γ; closes
    // β escalation esc-3930-295): a resolved `cell_type` of `Type::Keyed(_)` is
    // rejected there with a clear "sub-only collection kind" error and poisoned to
    // `Type::Error`. Keeping the resolver position-blind lets it stay reusable for
    // the legitimate `sub` position. `reify_eval::is_representable_cell_type`
    // returning `false` for `Type::Keyed` (engine_eval.rs, test
    // `is_representable_cell_type_rejects_keyed`) remains the runtime/eval-layer
    // backstop beneath the compile-time guard. This test pins the resolver's
    // position-blindness so that layering stays explicit.
    #[test]
    fn resolve_parameterized_keyed_is_position_blind_value_guard_deferred() {
        let reg = TypeAliasRegistry::new();
        let structure_names = TypeCtorTable::of_structure_names(["Vent"]);
        let trait_names = HashSet::new();
        let args = [named_type_expr("Vent")];

        let mut diags = Vec::new();
        let keyed = resolve_parameterized_builtin_type(
            "Keyed",
            &args,
            &module_ctx(&reg, &structure_names, &trait_names),
            None,
            &mut diags,
            SourceSpan::new(0, 0),
        );
        assert_eq!(
            keyed,
            Some(Type::Keyed(Box::new(Type::StructureRef("Vent".into())))),
            "Keyed<Vent> resolves structurally even in a value position",
        );
        assert!(
            diags.is_empty(),
            "type resolution is position-blind: no value-position diagnostic is emitted \
             here (the guard is deferred to γ/δ); got {:?}",
            diags,
        );
    }

    /// `structure def Foo<T = Beam::Material>` parses to a `QualifiedAssoc` default.
    /// `provisional_type_params` must defer gracefully (default = None) rather than
    /// panicking — resolution is deferred to task ιₑ.
    #[test]
    fn provisional_type_params_qualified_assoc_default_defers_to_none() {
        let span = reify_core::SourceSpan::new(0, 0);
        let decl = reify_ast::TypeParamDecl {
            name: "T".into(),
            bounds: vec![],
            default: Some(reify_ast::TypeExpr {
                kind: reify_ast::TypeExprKind::QualifiedAssoc {
                    base: Box::new(named_type_expr("Beam")),
                    trait_name: None,
                    member: "Material".into(),
                },
                span,
            }),
            span,
        };
        let result = provisional_type_params(&[decl], &ResolutionCtx::empty());
        assert_eq!(result.len(), 1, "expected one TypeParam");
        assert_eq!(result[0].name, "T");
        assert_eq!(
            result[0].default, None,
            "QualifiedAssoc default must be deferred (None) until task ιₑ resolves it"
        );
    }

    // ── DatumRef resolver (task #3116) ────────────────────────────────────────

    /// Regression: `resolve_type_name("Geometry")` must return `Some(Type::Geometry)`.
    /// Already passes — used as an anchor alongside the new DatumRef test.
    #[test]
    fn resolve_type_name_recognises_geometry() {
        assert_eq!(
            resolve_type_name("Geometry"),
            Some(Type::Geometry),
            "\"Geometry\" should resolve to Type::Geometry"
        );
    }

    /// Regression: `resolve_type_name("Solid")` must return `Some(Type::Geometry)` (legacy alias).
    /// Already passes — used as an anchor alongside the new DatumRef test.
    #[test]
    fn resolve_type_name_recognises_solid_as_geometry_alias() {
        assert_eq!(
            resolve_type_name("Solid"),
            Some(Type::Geometry),
            "\"Solid\" should resolve to Type::Geometry (legacy alias)"
        );
    }

    /// RED (step-1): `resolve_type_name("DatumRef")` must return `Some(Type::Geometry)`.
    ///
    /// `DatumRef` is the datum-reference handle type used in `tolerancing.ri`.
    /// It aliases the existing geometry-handle type (PRD §8 Q1 / task #3116 D2).
    /// Fails before step-2 adds `"DatumRef" => Some(Type::Geometry)` to `resolve_type_name`.
    #[test]
    fn resolve_type_name_recognises_datum_ref_as_geometry_handle() {
        assert_eq!(
            resolve_type_name("DatumRef"),
            Some(Type::Geometry),
            "\"DatumRef\" should resolve to Type::Geometry (datum-reference handle aliases the geometry-handle type)"
        );
    }

    // ── task 4231 β: substitute_type_params (return-type substitution) ──────
    //
    // Pure-function unit tests for the resolved-`Type`-walk that rewrites
    // `Type::TypeParam` leaves from a name→Type substitution map (PRD D3).

    /// Build a substitution map from (name, Type) pairs.
    fn subst_of(pairs: &[(&str, Type)]) -> HashMap<String, Type> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn substitute_bare_type_param_bound() {
        // (a) bare TypeParam("T") with {T: Real} → Real.
        let subst = subst_of(&[("T", Type::dimensionless_scalar())]);
        assert_eq!(
            substitute_type_params(&Type::TypeParam("T".to_string()), &subst),
            Type::dimensionless_scalar()
        );
    }

    #[test]
    fn substitute_unbound_type_param_passthrough() {
        // (b) unbound TypeParam("D") with {C: Real} → TypeParam("D") unchanged.
        let subst = subst_of(&[("C", Type::dimensionless_scalar())]);
        assert_eq!(
            substitute_type_params(&Type::TypeParam("D".to_string()), &subst),
            Type::TypeParam("D".to_string())
        );
    }

    #[test]
    fn substitute_inside_list() {
        // (c) List(TypeParam("T")) with {T: Int} → List(Int).
        let subst = subst_of(&[("T", Type::Int)]);
        assert_eq!(
            substitute_type_params(
                &Type::List(Box::new(Type::TypeParam("T".to_string()))),
                &subst
            ),
            Type::List(Box::new(Type::Int))
        );
    }

    #[test]
    fn substitute_field_partial() {
        // (d) Field{domain: TypeParam("D"), codomain: TypeParam("C")} with
        //     {C: Real} → Field{domain: TypeParam("D"), codomain: Real}.
        //     D stays unbound (nested partial substitution).
        let subst = subst_of(&[("C", Type::dimensionless_scalar())]);
        assert_eq!(
            substitute_type_params(
                &Type::Field {
                    domain: Box::new(Type::TypeParam("D".to_string())),
                    codomain: Box::new(Type::TypeParam("C".to_string())),
                },
                &subst
            ),
            Type::Field {
                domain: Box::new(Type::TypeParam("D".to_string())),
                codomain: Box::new(Type::dimensionless_scalar()),
            }
        );
    }

    #[test]
    fn substitute_map_both_bound() {
        // (e) Map(TypeParam("K"), TypeParam("V")) both bound → Map of concretes.
        let subst = subst_of(&[("K", Type::String), ("V", Type::Int)]);
        assert_eq!(
            substitute_type_params(
                &Type::Map(
                    Box::new(Type::TypeParam("K".to_string())),
                    Box::new(Type::TypeParam("V".to_string())),
                ),
                &subst
            ),
            Type::Map(Box::new(Type::String), Box::new(Type::Int))
        );
    }

    #[test]
    fn substitute_function_params_and_return() {
        // (f) Function{params:[TypeParam("T")], return_type: List(TypeParam("T"))}
        //     with {T: Real} → both positions substituted.
        let subst = subst_of(&[("T", Type::dimensionless_scalar())]);
        assert_eq!(
            substitute_type_params(
                &Type::Function {
                    params: vec![Type::TypeParam("T".to_string())],
                    return_type: Box::new(Type::List(Box::new(Type::TypeParam("T".to_string())))),
                },
                &subst
            ),
            Type::Function {
                params: vec![Type::dimensionless_scalar()],
                return_type: Box::new(Type::List(Box::new(Type::dimensionless_scalar()))),
            }
        );
    }

    #[test]
    fn substitute_recurses_into_quantity() {
        // (g) Tensor{rank, n, quantity: TypeParam("Q")} recurses into quantity.
        let subst = subst_of(&[("Q", Type::length())]);
        assert_eq!(
            substitute_type_params(
                &Type::Tensor {
                    rank: 2,
                    n: 3,
                    quantity: Box::new(Type::TypeParam("Q".to_string())),
                },
                &subst
            ),
            Type::Tensor {
                rank: 2,
                n: 3,
                quantity: Box::new(Type::length()),
            }
        );
    }

    #[test]
    fn substitute_non_typeparam_leaf_identity() {
        // (h) non-typeparam leaf (Int) with empty subst → identity.
        let subst = subst_of(&[]);
        assert_eq!(substitute_type_params(&Type::Int, &subst), Type::Int);
    }

    // ── task 4235 ζ: substitute_type_params dimension-param (D8) ────────────

    /// (a) A bound ScalarParam substitutes to the concrete Scalar type.
    ///
    /// RED until step-4: the leaves arm clones ScalarParam unchanged even when
    /// Q is in subst.
    #[test]
    fn substitute_scalar_param_bound_to_length() {
        let subst = subst_of(&[(
            "Q",
            Type::Scalar {
                dimension: DimensionVector::LENGTH,
            },
        )]);
        assert_eq!(
            substitute_type_params(&Type::ScalarParam("Q".to_string()), &subst),
            Type::Scalar {
                dimension: DimensionVector::LENGTH
            },
            "ScalarParam(\"Q\") with Q→Scalar{{LENGTH}} should substitute to Scalar{{LENGTH}}"
        );
    }

    /// (b) Nested dim-param in Vector3<Q> substitutes in the quantity slot.
    ///
    /// RED until step-4: the leaves arm returns ScalarParam unchanged, so the
    /// Vector quantity slot stays as ScalarParam rather than Scalar{LENGTH}.
    #[test]
    fn substitute_scalar_param_inside_vector3_quantity() {
        let subst = subst_of(&[(
            "Q",
            Type::Scalar {
                dimension: DimensionVector::LENGTH,
            },
        )]);
        assert_eq!(
            substitute_type_params(
                &Type::Vector {
                    n: 3,
                    quantity: Box::new(Type::ScalarParam("Q".to_string()))
                },
                &subst,
            ),
            Type::Vector {
                n: 3,
                quantity: Box::new(Type::Scalar {
                    dimension: DimensionVector::LENGTH
                })
            },
            "Vector3<ScalarParam(\"Q\")> with Q→LENGTH should become Vector3<Scalar{{LENGTH}}>"
        );
    }

    /// (c) Unbound ScalarParam passes through unchanged (R not in subst).
    ///
    /// GREEN even before step-4 (the leaves arm already clones ScalarParam).
    #[test]
    fn substitute_scalar_param_unbound_passthrough() {
        let subst = subst_of(&[(
            "Q",
            Type::Scalar {
                dimension: DimensionVector::LENGTH,
            },
        )]);
        assert_eq!(
            substitute_type_params(&Type::ScalarParam("R".to_string()), &subst),
            Type::ScalarParam("R".to_string()),
            "unbound ScalarParam(\"R\") should pass through unchanged"
        );
    }

    // ── Range<T> parameterized resolution (step-1 RED / task 4576) ───────────
    // `Range<Length>` and `Range<Real>` must resolve to the Range kind.
    // Arity guard: Range with 0 or 2 args must return None.
    // Fails until step-2 adds the "Range" arm to resolve_parameterized_builtin_type.

    #[test]
    fn resolve_parameterized_builtin_type_resolves_range_length() {
        let reg = TypeAliasRegistry::new();
        let args = [named_type_expr("Length")];
        let mut diags = Vec::new();
        let result = resolve_parameterized_builtin_type(
            "Range",
            &args,
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            None,
            &mut diags,
            SourceSpan::new(0, 0),
        );
        assert_eq!(
            result,
            Some(Type::Range(Box::new(Type::Scalar {
                dimension: DimensionVector::LENGTH,
            }))),
            "Range<Length> should resolve to Type::Range(Box::new(Type::Scalar{{LENGTH}}))",
        );
        assert!(diags.is_empty(), "no diagnostics expected; got {:?}", diags);
    }

    #[test]
    fn resolve_parameterized_builtin_type_resolves_range_real() {
        let reg = TypeAliasRegistry::new();
        let args = [named_type_expr("Real")];
        let mut diags = Vec::new();
        let result = resolve_parameterized_builtin_type(
            "Range",
            &args,
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            None,
            &mut diags,
            SourceSpan::new(0, 0),
        );
        assert_eq!(
            result,
            Some(Type::Range(Box::new(Type::dimensionless_scalar()))),
            "Range<Real> should resolve to Type::Range(dimensionless_scalar)",
        );
        assert!(diags.is_empty(), "no diagnostics expected; got {:?}", diags);
    }

    #[test]
    fn resolve_parameterized_builtin_type_range_arity_guard_zero() {
        let reg = TypeAliasRegistry::new();
        let mut diags = Vec::new();
        // Range with 0 args → Some(Type::Error) and one coded arity error (D5).
        let result = resolve_parameterized_builtin_type(
            "Range",
            &[],
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            None,
            &mut diags,
            SourceSpan::new(3, 9),
        );
        assert_eq!(
            result,
            Some(Type::Error),
            "Range with 0 type-args is an arity error",
        );
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].code, Some(DiagnosticCode::TypeArgArity));
        assert_eq!(
            diags[0].message,
            "E_TYPE_ARG_ARITY: builtin type 'Range' expects 1 type argument(s), got 0"
        );
    }

    #[test]
    fn resolve_parameterized_builtin_type_range_arity_guard_two() {
        let reg = TypeAliasRegistry::new();
        let args = [named_type_expr("Length"), named_type_expr("Angle")];
        let mut diags = Vec::new();
        // Range with 2 args → Some(Type::Error) and one coded arity error (D5).
        let result = resolve_parameterized_builtin_type(
            "Range",
            &args,
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            None,
            &mut diags,
            SourceSpan::new(3, 9),
        );
        assert_eq!(
            result,
            Some(Type::Error),
            "Range with 2 type-args is an arity error",
        );
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].code, Some(DiagnosticCode::TypeArgArity));
        assert_eq!(
            diags[0].message,
            "E_TYPE_ARG_ARITY: builtin type 'Range' expects 1 type argument(s), got 2"
        );
    }

    // ── task 4602 β: substitute_type_params for Applied / Projection ─────────
    // Pins that the recursive rebuild is correct: args are individually
    // substituted, the base is substituted, and the name/member are carried
    // through unchanged.  β = recurse/rebuild only — no projection reduction.
    // Uses the existing `subst_of` helper defined earlier in this test module.

    /// Applied{name, [TypeParam(T)]} with {T: StructureRef(X)} → Applied{name, [StructureRef(X)]}.
    #[test]
    fn substitute_applied_args_rebuilt_with_subst() {
        let subst = subst_of(&[("T", Type::StructureRef("X".to_string()))]);
        let applied = Type::applied("C", vec![Type::TypeParam("T".to_string())]);
        let result = substitute_type_params(&applied, &subst);
        assert_eq!(
            result,
            Type::applied("C", vec![Type::StructureRef("X".to_string())]),
            "Applied arg containing TypeParam(T) must be substituted"
        );
    }

    /// Applied{name, [StructureRef(Y), TypeParam(T)]} with {T: Int} →
    /// Applied{name, [StructureRef(Y), Int]}: partial substitution, first arg unchanged.
    #[test]
    fn substitute_applied_partial_arg_substitution() {
        let subst = subst_of(&[("T", Type::Int)]);
        let applied = Type::applied(
            "C",
            vec![
                Type::StructureRef("Y".to_string()),
                Type::TypeParam("T".to_string()),
            ],
        );
        let result = substitute_type_params(&applied, &subst);
        assert_eq!(
            result,
            Type::applied("C", vec![Type::StructureRef("Y".to_string()), Type::Int]),
            "Only the TypeParam arg should be substituted; concrete arg unchanged"
        );
    }

    /// Projection{TypeParam(T), "M"} with {T: StructureRef(X)} → Projection{StructureRef(X), "M"}.
    #[test]
    fn substitute_projection_base_rebuilt_with_subst() {
        let subst = subst_of(&[("T", Type::StructureRef("X".to_string()))]);
        let proj = Type::projection(Type::TypeParam("T".to_string()), "M");
        let result = substitute_type_params(&proj, &subst);
        assert_eq!(
            result,
            Type::projection(Type::StructureRef("X".to_string()), "M"),
            "Projection base containing TypeParam(T) must be substituted"
        );
    }

    /// Projection with an Applied base: Projection{Applied{C,[TypeParam(T)]}, "M"}
    /// with {T: StructureRef(X)} → Projection{Applied{C,[StructureRef(X)]}, "M"}.
    /// Exercises recursive substitution through nested constructors.
    #[test]
    fn substitute_projection_over_applied_base_recursively_rebuilt() {
        let subst = subst_of(&[("T", Type::StructureRef("X".to_string()))]);
        let proj = Type::projection(
            Type::applied("C", vec![Type::TypeParam("T".to_string())]),
            "M",
        );
        let result = substitute_type_params(&proj, &subst);
        assert_eq!(
            result,
            Type::projection(
                Type::applied("C", vec![Type::StructureRef("X".to_string())]),
                "M"
            ),
            "Nested Applied inside Projection base must be recursively substituted"
        );
    }

    /// Projection with a concrete (non-TypeParam) base is an identity under substitution.
    #[test]
    fn substitute_projection_concrete_base_identity() {
        let subst = subst_of(&[("T", Type::Int)]);
        let proj = Type::projection(Type::StructureRef("X".to_string()), "M");
        let result = substitute_type_params(&proj, &subst);
        assert_eq!(
            result,
            Type::projection(Type::StructureRef("X".to_string()), "M"),
            "Projection with concrete base must be unchanged by substitution"
        );
    }

    /// A default that names an earlier type parameter below its top level
    /// (`<A = Length, B = Option<A>>`, in the `TypeParam` form the full lowering
    /// gives the name, #5994) takes that parameter's filled argument at depth.
    #[test]
    fn argless_enum_annotation_fills_nested_earlier_param_default() {
        let defaulted = |name: &str, default: Type| reify_ir::TypeParam {
            name: name.to_string(),
            bounds: vec![],
            default: Some(default),
        };
        let type_params = [
            defaulted("A", Type::length()),
            defaulted(
                "B",
                Type::Option(Box::new(Type::TypeParam("A".to_string()))),
            ),
        ];
        let mut diagnostics = Vec::new();
        let ty = resolve_argless_enum_annotation(
            "E",
            &type_params,
            &mut diagnostics,
            reify_core::SourceSpan::new(0, 0),
        );
        assert!(
            diagnostics.is_empty(),
            "a fully defaulted enum must not be an arity error; got: {:?}",
            diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()
        );
        assert_eq!(
            ty,
            Type::applied(
                "E",
                vec![Type::length(), Type::Option(Box::new(Type::length()))]
            ),
            "`B = Option<A>` must fill as `Option<Length>`"
        );
    }

    // ── Real = Dimensionless in dimension position (task 4375 γ step-3) ───────
    // These four tests pin the Real-as-synonym-for-Dimensionless contract in
    // dimension-position resolution (resolve_dimension_type,
    // resolve_type_alias_expr_to_dimension, and the parameterized-builtin arms).
    // Tests (a)–(c) are RED until step-4 extends resolve_dimension_type.
    // Test (d) is already GREEN from α/4373 (type-position half); it is included
    // here as a regression-lock contract only.

    /// (a) `resolve_dimension_type("Real")` returns `Some(DIMENSIONLESS)` with
    /// zero diagnostics, and equals the `"Dimensionless"` result.
    ///
    /// RED until step-4 adds `|| name == "Real"` to the Dimensionless guard.
    #[test]
    fn resolve_dimension_type_real_is_dimensionless_synonym() {
        let te_real = named_type_expr("Real");
        let te_dimensionless = named_type_expr("Dimensionless");

        let mut diags_real = Vec::new();
        let result_real = resolve_dimension_type(&te_real, &mut diags_real);

        let mut diags_dim = Vec::new();
        let result_dim = resolve_dimension_type(&te_dimensionless, &mut diags_dim);

        assert_eq!(
            result_real,
            Some(DimensionVector::DIMENSIONLESS),
            "resolve_dimension_type(\"Real\") should return Some(DIMENSIONLESS)"
        );
        assert!(
            diags_real.is_empty(),
            "resolve_dimension_type(\"Real\") should produce no diagnostics; got: {:?}",
            diags_real
        );
        assert_eq!(
            result_real, result_dim,
            "resolve_dimension_type(\"Real\") must equal resolve_dimension_type(\"Dimensionless\")"
        );
    }

    /// (b) `resolve_type_alias_expr_to_dimension` returns the same value for
    /// `"Real"` and `"Dimensionless"`, with no diagnostics on either call.
    ///
    /// RED until step-4 adds `|| name == "Real"` to resolve_dimension_type.
    #[test]
    fn resolve_type_alias_expr_to_dimension_real_equals_dimensionless() {
        let reg = TypeAliasRegistry::new();
        let te_real = named_type_expr("Real");
        let te_dimensionless = named_type_expr("Dimensionless");

        let mut diags_real = Vec::new();
        let result_real =
            resolve_type_alias_expr_to_dimension(&te_real, &reg, None, &mut diags_real);

        let mut diags_dim = Vec::new();
        let result_dim =
            resolve_type_alias_expr_to_dimension(&te_dimensionless, &reg, None, &mut diags_dim);

        assert!(
            diags_real.is_empty(),
            "resolve_type_alias_expr_to_dimension(\"Real\") should produce no diagnostics; got: {:?}",
            diags_real
        );
        // Positive assertion: Real must actually resolve to DIMENSIONLESS, not just
        // match Dimensionless vacuously (e.g. both returning None with no diagnostic).
        assert_eq!(
            result_real,
            Some(DimensionVector::DIMENSIONLESS),
            "resolve_type_alias_expr_to_dimension(\"Real\") should return Some(DIMENSIONLESS)"
        );
        assert_eq!(
            result_real, result_dim,
            "Real and Dimensionless must resolve to the same dimension"
        );
    }

    /// (c) `Vector3<Real> == Vector3<Dimensionless>` and `Scalar<Real> == Scalar<Dimensionless>`,
    /// both `Some(...)`, no diagnostics.
    ///
    /// Calls `resolve_parameterized_builtin_type` with the current 8-arg signature
    /// (dim_param_names: &HashSet<String> was added in task 4234/ε).
    ///
    /// RED until step-4 adds `|| name == "Real"` to resolve_dimension_type.
    #[test]
    fn resolve_parameterized_builtin_type_real_equals_dimensionless_for_vector3_and_scalar() {
        let reg = TypeAliasRegistry::new();

        // Vector3<Real> vs Vector3<Dimensionless>
        let args_real = [reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::Named {
                name: "Real".to_string(),
                type_args: vec![],
            },
            span: reify_core::SourceSpan::new(0, 0),
        }];
        let args_dim = [reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::Named {
                name: "Dimensionless".to_string(),
                type_args: vec![],
            },
            span: reify_core::SourceSpan::new(0, 0),
        }];

        let mut diags_v3_real = Vec::new();
        let vec3_real = resolve_parameterized_builtin_type(
            "Vector3",
            &args_real,
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            None,
            &mut diags_v3_real,
            SourceSpan::new(0, 0),
        );

        let mut diags_v3_dim = Vec::new();
        let vec3_dim = resolve_parameterized_builtin_type(
            "Vector3",
            &args_dim,
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            None,
            &mut diags_v3_dim,
            SourceSpan::new(0, 0),
        );

        assert!(
            vec3_real.is_some(),
            "Vector3<Real> should resolve to Some(...)"
        );
        assert!(
            diags_v3_real.is_empty(),
            "Vector3<Real> should produce no diagnostics; got: {:?}",
            diags_v3_real
        );
        assert_eq!(
            vec3_real, vec3_dim,
            "Vector3<Real> must equal Vector3<Dimensionless>"
        );

        // Scalar<Real> vs Scalar<Dimensionless>
        let mut diags_sc_real = Vec::new();
        let scalar_real = resolve_parameterized_builtin_type(
            "Scalar",
            &args_real,
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            None,
            &mut diags_sc_real,
            SourceSpan::new(0, 0),
        );

        let mut diags_sc_dim = Vec::new();
        let scalar_dim = resolve_parameterized_builtin_type(
            "Scalar",
            &args_dim,
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            None,
            &mut diags_sc_dim,
            SourceSpan::new(0, 0),
        );

        assert!(
            scalar_real.is_some(),
            "Scalar<Real> should resolve to Some(...)"
        );
        assert!(
            diags_sc_real.is_empty(),
            "Scalar<Real> should produce no diagnostics; got: {:?}",
            diags_sc_real
        );
        assert_eq!(
            scalar_real, scalar_dim,
            "Scalar<Real> must equal Scalar<Dimensionless>"
        );
    }

    /// (d) Contract-lock: `resolve_type_name("Real") == resolve_type_name("Dimensionless")`.
    ///
    /// Already GREEN from α/4373 (`"Real" => Some(Type::dimensionless_scalar())`);
    /// included here only as a regression pin for the type-position half of the contract.
    #[test]
    fn resolve_type_name_real_equals_dimensionless_contract_lock() {
        assert_eq!(
            resolve_type_name("Real"),
            resolve_type_name("Dimensionless"),
            "resolve_type_name(\"Real\") must equal resolve_type_name(\"Dimensionless\") \
             (type-position contract, task 4375 γ)"
        );
    }

    // ── bare-Scalar rejection (task 4375 γ step-5) ───────────────────────────
    // These three tests pin the E_BARE_SCALAR contract:
    // (a) `resolve_type_name("Scalar")` returns `None` (no default arm).
    // (b) Bare `Scalar` through `resolve_type_expr` returns
    //     `Some(Type::Error)` + exactly one `BareScalarType` diagnostic.
    // (c) `Scalar<NotADimension>` emits at least one diagnostic but NONE
    //     with `BareScalarType` (the `type_args.is_empty()` guard lets the
    //     precise dimension error through).
    // All three are RED until step-6 removes the `"Scalar" => Some(Type::length())`
    // arm and adds the E_BARE_SCALAR guard in `resolve_type_expr`.

    /// (a) `resolve_type_name("Scalar")` must return `None` once the default
    /// `Type::length()` arm is removed.
    ///
    /// RED until step-6 deletes the `"Scalar" => Some(Type::length())` arm.
    #[test]
    fn resolve_type_name_scalar_returns_none_without_default_arm() {
        assert_eq!(
            resolve_type_name("Scalar"),
            None,
            "resolve_type_name(\"Scalar\") should return None \
             after the bare-Scalar default arm is removed (E_BARE_SCALAR, task 4375 γ)"
        );
    }

    /// (b) Bare `Scalar` (no type args) through `resolve_type_expr`
    /// must return `Some(Type::Error)` and push exactly one `BareScalarType`
    /// diagnostic with `Severity::Error`.
    ///
    /// RED until step-6 adds the E_BARE_SCALAR guard in `resolve_type_expr`.
    #[test]
    fn resolve_type_expr_with_aliases_bare_scalar_emits_bare_scalar_type() {
        let te = named_type_expr("Scalar"); // empty type_args
        let reg = TypeAliasRegistry::new();
        let mut diagnostics = Vec::new();

        let result = resolve_type_expr(
            &te,
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            &mut diagnostics,
        );

        assert_eq!(
            result,
            Some(Type::Error),
            "bare `Scalar` must resolve to Some(Type::Error) (poison sentinel, E_BARE_SCALAR)"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "bare `Scalar` must emit exactly one diagnostic; got: {:?}",
            diagnostics
        );
        assert_eq!(
            diagnostics[0].code,
            Some(DiagnosticCode::BareScalarType),
            "the diagnostic code must be BareScalarType; got: {:?}",
            diagnostics[0].code
        );
        assert_eq!(
            diagnostics[0].severity,
            reify_core::Severity::Error,
            "the diagnostic severity must be Error; got: {:?}",
            diagnostics[0].severity
        );
    }

    /// (c) `Scalar<NotADimension>` must NOT emit a `BareScalarType` diagnostic —
    /// only a bare unparameterised `Scalar` triggers E_BARE_SCALAR.
    ///
    /// The `type_args.is_empty()` guard in step-6 lets the precise "unknown
    /// dimension" error surface instead.
    ///
    /// RED until step-6 adds the guard (currently `Scalar<Q>` hits the Scalar
    /// default arm and the bad dimension arg may or may not error).
    #[test]
    fn resolve_type_expr_with_aliases_scalar_bad_dim_no_bare_scalar_type() {
        // Construct TypeExpr for `Scalar<NotADimension>` (one bad type arg).
        let te = reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::Named {
                name: "Scalar".to_string(),
                type_args: vec![named_type_expr("NotADimension")],
            },
            span: reify_core::SourceSpan::new(0, 0),
        };
        let reg = TypeAliasRegistry::new();
        let mut diagnostics = Vec::new();

        let _result = resolve_type_expr(
            &te,
            &module_ctx(&reg, &TypeCtorTable::default(), &HashSet::new()),
            &mut diagnostics,
        );

        // Must emit at least one diagnostic (unknown dimension "NotADimension"),
        // but NONE of them may have code BareScalarType.
        assert!(
            !diagnostics.is_empty(),
            "Scalar<NotADimension> should produce at least one diagnostic (unknown dimension)"
        );
        let bare_scalar_diags: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.code == Some(DiagnosticCode::BareScalarType))
            .collect();
        assert!(
            bare_scalar_diags.is_empty(),
            "Scalar<NotADimension> must NOT emit BareScalarType — \
             the type_args.is_empty() guard must let the dimension error through; \
             got BareScalarType diagnostics: {:?}",
            bare_scalar_diags
        );
    }

    // ── task 4604 δ amendment: resolve_type_arg_for_projection diagnostic coverage ──

    /// Non-Named type expressions in the type-arg position of a qualified-assoc
    /// base (e.g. an integer literal or function type where a structure name is
    /// expected) must emit a user-visible `UnresolvedType` diagnostic rather than
    /// silently poisoning to `Type::Error`.
    ///
    /// This pins the `_ => { diagnostic; Type::Error }` arm in
    /// `resolve_type_arg_for_projection`.  (reviewer_comprehensive robustness_consistency)
    #[test]
    fn resolve_type_arg_for_projection_non_named_emits_diagnostic() {
        // Build an IntegerLiteral TypeExpr — a non-Named shape invalid in this position.
        let int_literal_expr = reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::IntegerLiteral(5),
            span: reify_core::SourceSpan::new(0, 0),
        };
        let type_params: HashSet<String> = HashSet::new();
        let templates: HashMap<String, &TopologyTemplate> = HashMap::new();
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let span = reify_core::SourceSpan::new(0, 0);

        let result = resolve_type_arg_for_projection(
            &int_literal_expr,
            &type_params,
            &templates,
            &mut diagnostics,
            span,
        );

        assert_eq!(
            result,
            Type::Error,
            "non-Named type arg must return Type::Error"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "expected exactly one diagnostic for non-Named type arg; got: {:?}",
            diagnostics
        );
        assert_eq!(
            diagnostics[0].code,
            Some(DiagnosticCode::UnresolvedType),
            "diagnostic must be UnresolvedType; got: {:?}",
            diagnostics[0].code
        );
        assert!(
            diagnostics[0].message.contains("type name"),
            "message must mention 'type name'; got: {:?}",
            diagnostics[0].message
        );
    }

    /// S1 (task 4792): A parametric alias whose body uses a type param in
    /// dimensional-operator position (`Rate<Q: Dimension> = Q / Time`) must resolve
    /// at def-site with ZERO Error diagnostics — the unbound param must be deferred
    /// to use-site substitution rather than producing a spurious "cannot resolve 'Q'
    /// to a dimension type" Error.
    ///
    /// RED on base: the DimensionalOp arm of `resolve_type_alias_expr` passes the
    /// REAL diagnostics straight into `resolve_type_alias_expr_to_dimension`,
    /// ignoring `AliasInnerDiagPolicy`, so the unbound-param Error surfaces even
    /// under `Defer`.
    #[test]
    fn parametric_dimensional_alias_def_site_defers_unbound_param() {
        let span = reify_core::SourceSpan::new(0, 0);

        // Build `Rate<Q: Dimension> = Q / Time` as a TypeAliasDecl.
        let rate_decl = reify_ast::TypeAliasDecl {
            name: "Rate".to_string(),
            doc: None,
            is_pub: true,
            type_params: vec![reify_ast::TypeParamDecl {
                name: "Q".to_string(),
                bounds: vec!["Dimension".to_string()],
                default: None,
                span,
            }],
            type_expr: reify_ast::TypeExpr {
                kind: reify_ast::TypeExprKind::DimensionalOp {
                    op: reify_ast::DimOp::Div,
                    left: Box::new(reify_ast::TypeExpr {
                        kind: reify_ast::TypeExprKind::Named {
                            name: "Q".to_string(),
                            type_args: vec![],
                        },
                        span,
                    }),
                    right: Box::new(reify_ast::TypeExpr {
                        kind: reify_ast::TypeExprKind::Named {
                            name: "Time".to_string(),
                            type_args: vec![],
                        },
                        span,
                    }),
                },
                span,
            },
            span,
            content_hash: reify_core::ContentHash::of_str("Rate"),
            annotations: vec![],
        };

        let mut map: HashMap<String, &reify_ast::TypeAliasDecl> = HashMap::new();
        map.insert("Rate".to_string(), &rate_decl);

        let mut reg = TypeAliasRegistry::new();
        let mut resolving = HashSet::new();
        let mut diags: Vec<Diagnostic> = Vec::new();

        resolve_alias_dfs(
            "Rate",
            &map,
            &mut reg,
            &EnumShadow::default(),
            &mut resolving,
            &mut diags,
        );

        // (a) ZERO Severity::Error diagnostics — unbound 'Q' must be deferred, not surfaced.
        let errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == reify_core::Severity::Error)
            .collect();
        assert!(
            errors.is_empty(),
            "parametric alias def-site must produce zero Error diagnostics \
             (unbound param 'Q' in DimensionalOp must be deferred via inner_diag_policy); \
             got: {:?}",
            errors
        );

        // (b) The registry entry must exist with resolved_type: None and type_expr: Some(..).
        let entry = reg
            .lookup("Rate")
            .expect("Rate alias must be registered after resolve_alias_dfs");
        assert!(
            entry.resolved_type.is_none(),
            "parametric alias must have resolved_type: None at def-site; got: {:?}",
            entry.resolved_type
        );
        assert!(
            entry.type_expr.is_some(),
            "parametric alias must carry type_expr: Some(..) for use-site instantiation; got None"
        );
    }

    /// S2 regression (task 4792): A non-parametric dimensional alias whose operand
    /// fails to resolve (e.g. `Velocity = Length / NoSuchDim`) must still surface a
    /// `Severity::Error` diagnostic under the `Propagate` policy.
    ///
    /// This guards the `DimensionalOp` arm of `resolve_type_alias_expr` rewrite that
    /// introduced tmp_diags + `propagate_inner_diags_if_needed`.  A future refactor
    /// that accidentally swallows tmp_diags on the `Propagate` path would cause this
    /// test to fail before any user-visible regression.
    #[test]
    fn non_parametric_dimensional_alias_unresolvable_operand_surfaces_error() {
        let span = reify_core::SourceSpan::new(0, 0);

        // Build `Velocity = Length / NoSuchDim` — non-parametric, DimensionalOp,
        // right operand is not in the alias map and is not a known dimension type.
        let velocity_decl = reify_ast::TypeAliasDecl {
            name: "Velocity".to_string(),
            doc: None,
            is_pub: false,
            type_params: vec![], // non-parametric → Propagate policy
            type_expr: reify_ast::TypeExpr {
                kind: reify_ast::TypeExprKind::DimensionalOp {
                    op: reify_ast::DimOp::Div,
                    left: Box::new(reify_ast::TypeExpr {
                        kind: reify_ast::TypeExprKind::Named {
                            name: "Length".to_string(),
                            type_args: vec![],
                        },
                        span,
                    }),
                    right: Box::new(reify_ast::TypeExpr {
                        kind: reify_ast::TypeExprKind::Named {
                            name: "NoSuchDim".to_string(),
                            type_args: vec![],
                        },
                        span,
                    }),
                },
                span,
            },
            span,
            content_hash: reify_core::ContentHash::of_str("Velocity"),
            annotations: vec![],
        };

        let mut map: HashMap<String, &reify_ast::TypeAliasDecl> = HashMap::new();
        map.insert("Velocity".to_string(), &velocity_decl);

        let mut reg = TypeAliasRegistry::new();
        let mut resolving = HashSet::new();
        let mut diags: Vec<Diagnostic> = Vec::new();

        resolve_alias_dfs(
            "Velocity",
            &map,
            &mut reg,
            &EnumShadow::default(),
            &mut resolving,
            &mut diags,
        );

        // Under Propagate policy (non-parametric alias), a genuinely unresolvable
        // operand must surface at least one Error diagnostic.
        let errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == reify_core::Severity::Error)
            .collect();
        assert!(
            !errors.is_empty(),
            "non-parametric dimensional alias with unresolvable operand must produce \
             at least one Error diagnostic under Propagate policy; got none"
        );
    }

    // ── task #5429: module-local enum shadows a PRELUDE structure name ──────────
    //
    // PRD docs/prds/v0_6/uniform-member-access.md §4 M5 / D8. A module that
    // declares `enum Fit` and a `param fit : Fit` must lower that param to
    // `Type::Enum("Fit")`, NOT `Type::StructureRef("Fit")` — even though the
    // default prelude's `std.tolerancing` contributes a `structure def Fit`
    // (stdlib/tolerancing.ri:268) to `structure_names`.
    //
    // These tests pin the BARE-NAME PRECEDENCE rule of the override in
    // `resolve_type_expr`:
    //   builtin → type-param → alias → [shadowing local enum] → structure → trait,
    // and that it is inert for the applied `N<Args>` form and for every
    // non-`StructureRef` result. The shadow reaches the resolver as the
    // context's [`EnumShadow`] (#8643).

    /// Build a `HashSet<String>` from string literals — used for the shadow set,
    /// `structure_names`, `trait_names`, and `type_param_names` fixtures below.
    fn name_set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| (*n).to_string()).collect()
    }

    /// Build a `Named` TypeExpr WITH type args (the applied `N<Args>` form).
    /// `named_type_expr` above only builds the bare form.
    fn applied_type_expr(name: &str, args: &[&str]) -> reify_ast::TypeExpr {
        reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::Named {
                name: name.to_string(),
                type_args: args.iter().map(|a| named_type_expr(a)).collect(),
            },
            span: reify_core::SourceSpan::new(0, 0),
        }
    }

    /// Resolve `type_expr` through the resolver with the given name sets and,
    /// when `shadow` is `Some`, that enum shadow, discarding diagnostics (none
    /// of these cases asserts on them).
    fn resolve_kinded(
        type_expr: &reify_ast::TypeExpr,
        type_param_names: &HashSet<String>,
        alias_registry: &TypeAliasRegistry,
        structure_names: &HashSet<String>,
        trait_names: &HashSet<String>,
        shadow: Option<&EnumShadow>,
    ) -> Option<Type> {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let ctors = TypeCtorTable::of_structure_names(structure_names.iter().cloned());
        let base = module_ctx(alias_registry, &ctors, trait_names);
        let rctx = match shadow {
            Some(shadow) => base.with_enum_shadow(shadow),
            None => base,
        };
        resolve_type_expr(
            type_expr,
            &rctx.with_plain_type_params(type_param_names),
            &mut diagnostics,
        )
    }

    /// An enum shadow of `names`, none of them generic.
    fn shadow_of(names: &[&str]) -> EnumShadow {
        EnumShadow::new(name_set(names), HashSet::new())
    }

    /// Case 1 — the defect itself. With a context whose shadow holds
    /// `"Fit"`, a bare `Fit` resolves to `Type::Enum("Fit")` even though `"Fit"`
    /// is in `structure_names` (standing in for the prelude
    /// `std.tolerancing.Fit` structure def).
    #[test]
    fn local_enum_shadows_prelude_structure_name() {
        let reg = TypeAliasRegistry::new();
        let structure_names = name_set(&["Fit"]);
        let shadow = shadow_of(&["Fit"]);

        let result = resolve_kinded(
            &named_type_expr("Fit"),
            &HashSet::new(),
            &reg,
            &structure_names,
            &HashSet::new(),
            Some(&shadow),
        );

        assert_eq!(
            result,
            Some(Type::Enum("Fit".to_string())),
            "a module-local `enum Fit` must shadow the prelude `structure def Fit` \
             in a param position; got {result:?}"
        );
    }

    /// Case 2 — inertness. A context built WITHOUT a shadow has an empty one, so
    /// the identical input keeps today's `StructureRef` resolution. This is what
    /// makes the override a no-op wherever a context carries no shadow.
    #[test]
    fn no_shadow_leaves_structure_resolution_unchanged() {
        let reg = TypeAliasRegistry::new();
        let structure_names = name_set(&["Fit"]);

        let result = resolve_kinded(
            &named_type_expr("Fit"),
            &HashSet::new(),
            &reg,
            &structure_names,
            &HashSet::new(),
            None,
        );

        assert_eq!(
            result,
            Some(Type::StructureRef("Fit".to_string())),
            "a context without a shadow has an empty shadow set and \
             structure-name resolution must be untouched; got {result:?}"
        );
    }

    /// Case 3 — the applied-form regression oracle for the `type_args.is_empty()`
    /// conjunct. A prototype that put this override INSIDE
    /// `resolve_type_with_aliases` (which cannot see `type_args`) broke four tests
    /// in `tests/generic_enum_pattern_binder_tests.rs`: `Result<Length, String>`
    /// collapsed to `Enum("Result")` instead of reaching the generic-enum
    /// `Applied` path (since task 9358 α₁ the applied-enum arm, step 2b, which
    /// reads the constructor table's enums, not the shadow).
    ///
    /// Both applied shapes are pinned: `"Result"` absent from the table (the
    /// shadow alone must not resolve it to the bare enum) and present as a
    /// structure (the structure-with-args arm, which must still yield
    /// `Type::Applied`).
    #[test]
    fn applied_form_is_not_shadowed() {
        let reg = TypeAliasRegistry::new();
        let shadow = shadow_of(&["Result"]);
        let applied = applied_type_expr("Result", &["Length"]);

        // (a) generic-enum shape: not a structure name.
        let result = resolve_kinded(
            &applied,
            &HashSet::new(),
            &reg,
            &HashSet::new(),
            &HashSet::new(),
            Some(&shadow),
        );
        assert!(
            result.is_none(),
            "an applied `Result<Length>` the table does not hold must stay unresolved \
             here, never the shadow's bare enum; got {result:?}"
        );

        // (b) structure-with-args shape: the existing Applied arm still wins.
        // `Result` is declared with one type parameter, so the one written
        // argument binds.
        let ctors = TypeCtorTable::new(
            [(
                "Result".to_string(),
                CtorTypeParams::Compiled(vec![reify_ir::TypeParam {
                    name: "T".to_string(),
                    bounds: vec![],
                    default: None,
                }]),
            )],
            std::iter::empty(),
        );
        let no_traits = HashSet::new();
        let structure_result = resolve_type_expr(
            &applied,
            &module_ctx(&reg, &ctors, &no_traits).with_enum_shadow(&shadow),
            &mut Vec::new(),
        );
        assert!(
            matches!(structure_result, Some(Type::Applied { ref name, .. }) if name == "Result"),
            "an applied form whose name is a structure name must keep resolving via \
             the structure-with-args arm to Type::Applied; got {structure_result:?}"
        );
    }

    /// Case 4 — builtin precedence. The override only fires on a `StructureRef`
    /// result, and builtins return before the structure arm inside
    /// `resolve_type_with_aliases`, so `enum Length { … }` cannot shadow the
    /// builtin LENGTH dimension.
    #[test]
    fn builtin_wins_over_shadowing_enum() {
        let reg = TypeAliasRegistry::new();
        let shadow = shadow_of(&["Length"]);

        let result = resolve_kinded(
            &named_type_expr("Length"),
            &HashSet::new(),
            &reg,
            &name_set(&["Length"]),
            &HashSet::new(),
            Some(&shadow),
        );

        assert_eq!(
            result,
            Some(Type::Scalar {
                dimension: DimensionVector::LENGTH
            }),
            "the builtin `Length` dimension must outrank a same-named shadowing \
             local enum; got {result:?}"
        );
    }

    /// Case 5 — type-param precedence (same mechanism as case 4: type params
    /// resolve before the structure arm).
    #[test]
    fn type_param_wins_over_shadowing_enum() {
        let reg = TypeAliasRegistry::new();
        let shadow = shadow_of(&["T"]);

        let result = resolve_kinded(
            &named_type_expr("T"),
            &name_set(&["T"]),
            &reg,
            &name_set(&["T"]),
            &HashSet::new(),
            Some(&shadow),
        );

        assert_eq!(
            result,
            Some(Type::TypeParam("T".to_string())),
            "an in-scope type parameter must outrank a same-named shadowing local \
             enum; got {result:?}"
        );
    }

    /// Case 6 — alias precedence. A registered non-parameterized alias resolves
    /// before the structure arm, so it also outranks the shadow set.
    #[test]
    fn alias_wins_over_shadowing_enum() {
        let reg = one_entry_alias_registry("Foo", DimensionVector::MASS, false);
        let shadow = shadow_of(&["Foo"]);

        let result = resolve_kinded(
            &named_type_expr("Foo"),
            &HashSet::new(),
            &reg,
            &name_set(&["Foo"]),
            &HashSet::new(),
            Some(&shadow),
        );

        assert_eq!(
            result,
            Some(Type::Scalar {
                dimension: DimensionVector::MASS
            }),
            "a registered non-parameterized alias must outrank a same-named \
             shadowing local enum; got {result:?}"
        );
    }

    /// Case 7 — the override is `StructureRef`-only by design. A name that is a
    /// TRAIT (and not a structure) keeps resolving to `Type::TraitObject` even
    /// while the shadow set holds it; local-enum-vs-prelude-TRAIT collisions are
    /// explicitly out of scope for #5429.
    #[test]
    fn trait_object_is_not_shadowed() {
        let reg = TypeAliasRegistry::new();
        let shadow = shadow_of(&["Spec"]);

        let result = resolve_kinded(
            &named_type_expr("Spec"),
            &HashSet::new(),
            &reg,
            &HashSet::new(),
            &name_set(&["Spec"]),
            Some(&shadow),
        );

        assert_eq!(
            result,
            Some(Type::TraitObject("Spec".to_string())),
            "the shadow override is StructureRef-only: a trait name must keep \
             resolving to Type::TraitObject; got {result:?}"
        );
    }

    /// Case 8 — derivation never mutates: a context derived with another shadow
    /// REPLACES the shadow for the derived context only, and the context it was
    /// derived from keeps its own.
    #[test]
    fn derived_shadow_ctx_leaves_parent_unchanged() {
        let reg = TypeAliasRegistry::new();
        let structure_names = TypeCtorTable::of_structure_names(["Outer", "Inner"]);
        let traits = HashSet::new();
        let resolve = |rctx: &ResolutionCtx, name: &str| {
            resolve_type_expr(&named_type_expr(name), rctx, &mut Vec::new())
        };

        let outer = shadow_of(&["Outer"]);
        let inner = shadow_of(&["Inner"]);
        let parent = module_ctx(&reg, &structure_names, &traits).with_enum_shadow(&outer);
        let child = parent.with_enum_shadow(&inner);

        assert_eq!(
            resolve(&child, "Inner"),
            Some(Type::Enum("Inner".to_string())),
            "the derived context's shadow must be live under it"
        );
        assert_eq!(
            resolve(&child, "Outer"),
            Some(Type::StructureRef("Outer".to_string())),
            "the derived shadow REPLACES the parent's — the outer name must not \
             still shadow under the child"
        );
        assert_eq!(
            resolve(&parent, "Outer"),
            Some(Type::Enum("Outer".to_string())),
            "deriving the child must leave the parent's shadow in place"
        );
        assert_eq!(
            resolve(&parent, "Inner"),
            Some(Type::StructureRef("Inner".to_string())),
            "the child's shadow must not leak into the parent"
        );
    }

    // ── EnumTable: the hide set travels with the enum table (#8643 step-2) ──

    /// A non-generic, private test enum named `name`.
    fn table_enum(name: &str) -> reify_ir::EnumDef {
        reify_ir::EnumDef {
            name: name.to_string(),
            variants: vec!["V".into()],
            doc: None,
            type_params: vec![],
            is_pub: false,
        }
    }

    fn names_of<'a>(it: impl Iterator<Item = &'a reify_ir::EnumDef>) -> Vec<String> {
        it.map(|e| e.name.clone()).collect()
    }

    #[test]
    fn enum_table_nameable_skips_hidden() {
        let table = EnumTable::new(
            vec![table_enum("A"), table_enum("B")],
            HashSet::from(["B".to_string()]),
        );
        assert_eq!(names_of(table.nameable()), vec!["A".to_string()]);
        // Type-directed reads keep the whole table.
        assert_eq!(table.all_including_hidden().len(), 2);
        assert_eq!(
            names_of(table.all_including_hidden().iter()),
            vec!["A".to_string(), "B".to_string()]
        );
    }

    #[test]
    fn enum_table_revealing_narrows_hide_set() {
        let table = EnumTable::new(
            vec![table_enum("A"), table_enum("B")],
            HashSet::from(["B".to_string()]),
        );
        let revealed = table.revealing(&HashSet::from(["B".to_string()]));
        assert_eq!(
            names_of(revealed.nameable()),
            vec!["A".to_string(), "B".to_string()]
        );
        // A value, not a mutation: the original still hides B.
        assert_eq!(names_of(table.nameable()), vec!["A".to_string()]);
    }

    #[test]
    fn enum_table_all_nameable_hides_nothing() {
        let table = EnumTable::all_nameable(vec![table_enum("A"), table_enum("B")]);
        assert_eq!(
            names_of(table.nameable()),
            vec!["A".to_string(), "B".to_string()]
        );
        assert_eq!(
            names_of(EnumTable::default().nameable()),
            Vec::<String>::new()
        );
    }

    // ── ResolutionCtx: one context argument for the resolution name sets (#8643 step-4) ──

    #[test]
    fn empty_ctx_resolves_builtins_only() {
        let mut diags = Vec::new();
        assert_eq!(
            resolve_type_expr(
                &named_type_expr("Length"),
                &ResolutionCtx::empty(),
                &mut diags
            ),
            resolve_type_name("Length"),
        );
        assert!(resolve_type_name("Length").is_some());
        // A structure name is unknown to the empty context...
        assert_eq!(
            resolve_type_expr(
                &named_type_expr("Bracket"),
                &ResolutionCtx::empty(),
                &mut diags
            ),
            None,
        );
        // ...and known to a module context that declares it.
        let reg = TypeAliasRegistry::new();
        let structs = TypeCtorTable::of_structure_names(["Bracket"]);
        let traits = name_set(&[]);
        assert_eq!(
            resolve_type_expr(
                &named_type_expr("Bracket"),
                &module_ctx(&reg, &structs, &traits),
                &mut diags
            ),
            Some(Type::StructureRef("Bracket".to_string())),
        );
        assert!(diags.is_empty(), "no diagnostics expected, got: {diags:?}");
    }

    #[test]
    fn with_type_params_binds_type_param_and_leaves_parent_unchanged() {
        let reg = TypeAliasRegistry::new();
        let structs = TypeCtorTable::default();
        let traits = name_set(&[]);
        let base = module_ctx(&reg, &structs, &traits);
        let type_params = name_set(&["T"]);
        let dim_params = name_set(&[]);
        let child = base.with_type_params(&type_params, &dim_params);
        let mut diags = Vec::new();
        assert_eq!(
            resolve_type_expr(&named_type_expr("T"), &child, &mut diags),
            Some(Type::TypeParam("T".to_string())),
        );
        // Deriving never mutates the parent.
        assert_eq!(
            resolve_type_expr(&named_type_expr("T"), &base, &mut diags),
            None
        );
    }

    #[test]
    fn dim_params_default_empty_and_kinded_entry_collapses() {
        let reg = TypeAliasRegistry::new();
        let structs = TypeCtorTable::default();
        let traits = name_set(&[]);
        let base = module_ctx(&reg, &structs, &traits);
        let q = name_set(&["Q"]);
        let kinded = base.with_type_params(&q, &q);

        // A bare dimension-kinded param is a kind error, poisoned.
        let mut diags = Vec::new();
        assert_eq!(
            resolve_type_expr(&named_type_expr("Q"), &kinded, &mut diags),
            Some(Type::Error),
        );
        assert!(
            diags
                .iter()
                .any(|d| d.code == Some(DiagnosticCode::DimParamKind)),
            "expected a DimParamKind diagnostic, got: {diags:?}"
        );

        // In a dimension slot it is a ScalarParam.
        let mut diags = Vec::new();
        assert_eq!(
            resolve_type_expr(&applied_type_expr("Scalar", &["Q"]), &kinded, &mut diags),
            Some(Type::ScalarParam("Q".to_string())),
        );
        assert!(diags.is_empty(), "no diagnostics expected, got: {diags:?}");
    }

    // ── The context's alias stack (#8643 step-6) ──

    #[test]
    fn entering_same_entry_twice_is_a_cycle() {
        let reg = one_entry_alias_registry("X", DimensionVector::MASS, false);
        let structs = TypeCtorTable::default();
        let traits = name_set(&[]);
        let rctx = module_ctx(&reg, &structs, &traits);
        let e = reg.lookup("X").expect("registered");

        let frame = rctx
            .alias_frame(e)
            .expect("an entry not on the stack yields a frame");
        let child = rctx.entering(&frame);
        assert!(
            child.alias_frame(e).is_none(),
            "re-entering an entry already on the stack is a cycle"
        );
        // The stack is persistent: entering derived a child, the parent is
        // unchanged.
        assert!(rctx.alias_frame(e).is_some());
    }

    #[test]
    fn same_name_distinct_entries_are_not_a_cycle() {
        // The #10354 rule: identity is the ENTRY, not the alias name.
        let reg_a = one_entry_alias_registry("X", DimensionVector::MASS, false);
        let reg_b = one_entry_alias_registry("X", DimensionVector::MASS, false);
        let a = reg_a.lookup("X").expect("registered");
        let b = reg_b.lookup("X").expect("registered");
        let structs = TypeCtorTable::default();
        let traits = name_set(&[]);
        let rctx = module_ctx(&reg_a, &structs, &traits);

        let frame_a = rctx.alias_frame(a).expect("a is not on the stack");
        let child = rctx.entering(&frame_a);
        let frame_b = child
            .alias_frame(b)
            .expect("a same-named entry of another registry is not a cycle");
        // Deeper down the stack, the first entry is still on it.
        let grandchild = child.entering(&frame_b);
        assert!(grandchild.alias_frame(a).is_none());
        assert!(grandchild.alias_frame(b).is_none());
    }

    // ── The enum fallback as a context field (#8643 step-8) ──

    /// A private test enum named `name` with the type parameters `params`,
    /// none of them defaulted.
    fn generic_table_enum(name: &str, params: &[&str]) -> reify_ir::EnumDef {
        reify_ir::EnumDef {
            type_params: params
                .iter()
                .map(|p| reify_ir::TypeParam {
                    name: (*p).to_string(),
                    bounds: vec![],
                    default: None,
                })
                .collect(),
            ..table_enum(name)
        }
    }

    #[test]
    fn enum_fallback_resolves_enum_inside_option_only_when_present() {
        let table = EnumTable::all_nameable(vec![table_enum("Mode")]);
        let fb = EnumFallback::of(&table);
        let option_mode = applied_type_expr("Option", &["Mode"]);

        let mut diags = Vec::new();
        assert_eq!(
            resolve_type_expr(
                &option_mode,
                &ResolutionCtx::empty().with_enum_fallback(&fb),
                &mut diags,
            ),
            Some(Type::Option(Box::new(Type::Enum("Mode".to_string())))),
        );
        assert!(diags.is_empty(), "no diagnostics expected, got: {diags:?}");

        // An absent fallback means "not installed": the enum is not in scope.
        let mut diags = Vec::new();
        assert_eq!(
            resolve_type_expr(&option_mode, &ResolutionCtx::empty(), &mut diags),
            None,
        );
    }

    #[test]
    fn enum_fallback_skips_hidden_enums() {
        let table = EnumTable::new(
            vec![table_enum("Mode")],
            HashSet::from(["Mode".to_string()]),
        );
        let fb = EnumFallback::of(&table);
        let mut diags = Vec::new();
        assert_eq!(
            resolve_type_expr(
                &named_type_expr("Mode"),
                &ResolutionCtx::empty().with_enum_fallback(&fb),
                &mut diags,
            ),
            None,
            "a hidden enum may not be spelled, even under the fallback"
        );
    }

    #[test]
    fn generic_enum_bare_name_takes_arity_rule() {
        let table = EnumTable::all_nameable(vec![generic_table_enum("Pair", &["A", "B"])]);
        let fb = EnumFallback::of(&table);
        let mut diags = Vec::new();
        let resolved = resolve_type_expr(
            &named_type_expr("Pair"),
            &ResolutionCtx::empty().with_enum_fallback(&fb),
            &mut diags,
        );
        // Exactly what resolve_argless_enum_annotation reports for a generic
        // enum with no defaults: the binder's coded arity error, and the
        // poisoned `Type::Error` (task 9358 α₁), never the bare enum type.
        let mut expected_diags = Vec::new();
        let expected = resolve_argless_enum_annotation(
            "Pair",
            &generic_table_enum("Pair", &["A", "B"]).type_params,
            &mut expected_diags,
            reify_core::SourceSpan::new(0, 0),
        );
        assert_eq!(expected, Type::Error);
        assert_eq!(resolved, Some(expected));
        assert_eq!(
            diags
                .iter()
                .map(|d| (d.code, d.message.clone()))
                .collect::<Vec<_>>(),
            vec![(
                Some(DiagnosticCode::TypeArgArity),
                "E_TYPE_ARG_ARITY: enum 'Pair' expects 2 type argument(s), got 0".to_string()
            )],
        );
        assert_eq!(
            diags.iter().map(|d| d.message.clone()).collect::<Vec<_>>(),
            expected_diags
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>(),
        );
    }

    // ── The enum shadow as a context value (#8643 step-10) ──

    /// A type parameter `name`, defaulted to the bare name `default` when given.
    fn type_param_decl(name: &str, default: Option<&str>) -> reify_ast::TypeParamDecl {
        reify_ast::TypeParamDecl {
            name: name.into(),
            bounds: vec![],
            default: default.map(named_type_expr),
            span: reify_core::SourceSpan::new(0, 0),
        }
    }

    /// #6399's rule, which reads the shadow's GENERIC members: a type-parameter
    /// default naming a non-generic shadowing enum lowers to the enum, one naming
    /// a generic shadowing enum keeps the `StructureRef` fallback, and a sibling
    /// type parameter outranks the shadow.
    #[test]
    fn provisional_type_params_generic_shadowing_default_keeps_structure_ref() {
        let shadow = EnumShadow::new(name_set(&["G", "P"]), name_set(&["G"]));
        let rctx = ResolutionCtx::empty().with_enum_shadow(&shadow);
        let defaults = |decls: &[reify_ast::TypeParamDecl]| {
            provisional_type_params(decls, &rctx)
                .into_iter()
                .map(|tp| tp.default)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            defaults(&[
                type_param_decl("A", Some("P")),
                type_param_decl("B", Some("G")),
            ]),
            vec![
                Some(Type::Enum("P".to_string())),
                Some(Type::StructureRef("G".to_string())),
            ],
        );
        assert_eq!(
            defaults(&[type_param_decl("A", Some("P")), type_param_decl("P", None)]),
            vec![Some(Type::StructureRef("P".to_string())), None],
            "a sibling type parameter named P outranks the shadowing enum P"
        );
    }

    // ── Which parameters a written default sees (`ctor_type_params`) ──

    /// A type parameter `name` whose default is `List<arg>`.
    fn list_default_param(name: &str, arg: &str) -> reify_ast::TypeParamDecl {
        reify_ast::TypeParamDecl {
            default: Some(applied_type_expr("List", &[arg])),
            ..type_param_decl(name, None)
        }
    }

    /// `ctor_type_params`' resolved defaults of a local constructor declaring
    /// `decls`, in declaration order.
    fn resolved_defaults(decls: Vec<reify_ast::TypeParamDecl>) -> Vec<Option<Type>> {
        ctor_type_params(&CtorTypeParams::Written(decls), &ResolutionCtx::empty())
            .iter()
            .map(|tp| tp.default.clone())
            .collect()
    }

    /// Only the parameters declared EARLIER than a default are in scope for it.
    /// An earlier sibling is (the control, which proves the probe can see a
    /// type parameter at all); the parameter's own name and a later sibling are
    /// not, so a default naming either keeps the lowering instead of resolving to
    /// a `TypeParam`.
    #[test]
    fn ctor_type_params_default_sees_only_earlier_params() {
        let list_of = |ty: Type| Some(Type::List(Box::new(ty)));
        let type_param = |name: &str| Type::TypeParam(name.to_string());

        // Control: `<T, L = List<T>>` — `T` is an earlier sibling.
        let earlier = resolved_defaults(vec![
            type_param_decl("T", None),
            list_default_param("L", "T"),
        ]);
        assert_eq!(
            earlier,
            vec![None, list_of(type_param("T"))],
            "an earlier sibling is in scope for a default"
        );

        // `<T = List<T>>` — a default naming its own parameter.
        let own = resolved_defaults(vec![list_default_param("T", "T")]);
        assert_ne!(
            own,
            vec![list_of(type_param("T"))],
            "a parameter's own name must not be in scope for its own default"
        );

        // `<A = List<B>, B>` — a default naming a LATER sibling.
        let later = resolved_defaults(vec![
            list_default_param("A", "B"),
            type_param_decl("B", None),
        ]);
        assert_ne!(
            later,
            vec![list_of(type_param("B")), None],
            "a later sibling must not be in scope for an earlier default"
        );
    }

    /// A constructor with no written default resolves nothing: its parameters
    /// come back exactly as `provisional_type_params` lowered them, and a parameter
    /// after the last default keeps its (absent) default.
    #[test]
    fn ctor_type_params_without_a_default_is_the_lowering() {
        let rctx = ResolutionCtx::empty();

        let none = vec![type_param_decl("A", None), type_param_decl("B", None)];
        assert_eq!(resolved_defaults(none.clone()), vec![None, None]);

        let trailing = vec![list_default_param("A", "Int"), type_param_decl("B", None)];
        let resolved = resolved_defaults(trailing.clone());
        assert_eq!(resolved.len(), trailing.len());
        assert_eq!(resolved[0], Some(Type::List(Box::new(Type::Int))));
        assert_eq!(
            resolved[1],
            provisional_type_params(&trailing, &rctx)[1].default
        );
    }
}

#[cfg(test)]
mod ctor_default_tests;

#[cfg(test)]
mod type_param_default_tests;
