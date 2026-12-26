//! What a unit of source means, as one hash: the content a unit is compared
//! and keyed by. It holds no name of the definition the unit belongs to and
//! no source position: the compiled tree's hash covers neither, its
//! references are local to it, and a read of the instance itself, with a
//! trait call dispatched on it, is hashed by meaning, not by the conformer's
//! name. A meta read is hashed as the string its block gives the key, so it
//! names no definition and changes with the block's value. Each constructor
//! call, in the unit's tree or in a function it reaches, is hashed by the
//! definition it resolves to (its path text), since the instance it makes
//! declares that definition. It holds the body of every
//! function the unit reaches, since editing one changes what the unit
//! computes (docs/prds/instances-on-the-core.md Part 11, item 5).

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::ControlFlow;
use std::rc::Rc;

use reify_compiler::{TopologyTemplate, assoc_fn_symbol, is_known_builtin};
use reify_core::hash::ContentHash;
use reify_core::{DefinitionName, InstancePath, PathName, PathStep, Type, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value};

use crate::module_context::{ModuleContext, ModuleSet};
use crate::reached_functions::{Reached, named_in};
use crate::reference_table::{
    ElementOf, InstanceQuery, Reference, ReferenceRead, ReferenceRoot, ReferenceTable, Roots,
};

/// The version of the built-in code a unit's operators and built-in
/// functions run, folded into every unit's content. Bump it when what a
/// built-in computes changes.
const BUILT_IN_CODE_VERSION: u64 = 1;

/// A unit's content: equal for two units that mean the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnitContent(ContentHash);

impl UnitContent {
    pub fn hash(self) -> ContentHash {
        self.0
    }

    /// The content of a unit the second output builds from pieces of other
    /// units (`crate::assembled_unit`, leaf ε₁ #11838), derived from them:
    /// `tag` says what it is built as, each piece is the content of the
    /// unit it stands in, whose units those are and its place there, and
    /// `structure` says how the pieces combine (signs, factor roles, a
    /// measure's shape). Equal pieces combined the same way mean the same,
    /// so equal content still means equal meaning; the same subexpression
    /// reached through a `let` is a different piece, which costs only
    /// sharing between two roots.
    pub(crate) fn assembled<'p>(
        tag: u64,
        pieces: impl IntoIterator<Item = (UnitContent, u64, &'p [usize])>,
        structure: &[u64],
    ) -> Self {
        let mut parts = vec![ContentHash::of_u64(tag)];
        for (content, units, place) in pieces {
            parts.push(content.0);
            parts.push(ContentHash::of_u64(units));
            parts.push(ContentHash::of_u64(place.len() as u64));
            parts.extend(place.iter().map(|&index| ContentHash::of_u64(index as u64)));
        }
        parts.push(ContentHash::of_u64(structure.len() as u64));
        parts.extend(structure.iter().map(|&word| ContentHash::of_u64(word)));
        UnitContent(ContentHash::combine_all(parts))
    }
}

/// What the walk of a unit's tree and of the functions it reaches finds.
pub(crate) struct Walked<'p, 'm> {
    pub(crate) content: UnitContent,
    /// The functions folded, each with its declaring module, in fold order.
    pub(crate) reached: Vec<Reached<'p, 'm>>,
    /// The name of the first call, in walk order, that the existing compile
    /// left a built-in's call although no built-in has its name and the
    /// module it is written in binds a function written in source of that
    /// name: a call of the function itself, or of one declared after it,
    /// in its body (#7686).
    pub(crate) unresolved_call: Option<String>,
}

/// The content of the unit whose named tree is `tree`, whose references are
/// `references`, whose roots are `roots` and whose text is `text`'s, among
/// `modules`. `tree` must be the unit's named tree, the output of
/// [`ConstructorSites::named_in`](crate::constructor_sites::ConstructorSites::named_in):
/// each constructor node in it names the definition it resolves to by path
/// text, so its hash covers that definition. A reached function's body is
/// named here, as its declaring module binds each name.
///
/// A function the tree reaches, calling it or through a function that does,
/// is folded in once, in the order a depth-first walk in tree order first
/// calls it; a call with no body here, a built-in's, is the built-in code's
/// version. A function's content is taken from `functions`, computed there
/// the first time any unit reaches it.
pub(crate) fn content<'p, 'm>(
    tree: &CompiledExpr,
    references: &ReferenceTable,
    roots: &Roots<'_>,
    text: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
    functions: &mut FunctionContents<'m>,
) -> Walked<'p, 'm> {
    let own = InstanceReads::of_unit(references, roots, modules);
    let mut callees = Callees {
        modules,
        own: &own,
        functions,
        folded: HashSet::new(),
        contents: Vec::new(),
        reached: Vec::new(),
        unresolved_call: None,
    };
    callees.visit(tree, text);
    let parts = [
        ContentHash::of_u64(BUILT_IN_CODE_VERSION),
        own.by_meaning(meta_reads_by_meaning(tree, roots.instance, modules))
            .content_hash,
    ]
    .into_iter()
    .chain(references.iter().map(reference_content))
    .chain(callees.contents);
    Walked {
        content: UnitContent(ContentHash::combine_all(parts)),
        reached: callees.reached,
        unresolved_call: callees.unresolved_call,
    }
}

/// The content of each function the units of one lowering reach, with its
/// body by meaning, each computed once: a body per function, a content per
/// function and the conformer a call of it is dispatched on, if any.
#[derive(Default)]
pub(crate) struct FunctionContents<'m> {
    bodies: HashMap<ByAddress<'m, CompiledFunction>, Rc<FunctionBody>>,
    contents: HashMap<
        (
            ByAddress<'m, CompiledFunction>,
            Option<ByAddress<'m, TopologyTemplate>>,
        ),
        ContentHash,
    >,
}

impl<'m> FunctionContents<'m> {
    /// The body of `function`, which `declaring` declares, with each
    /// constructor in it naming the definition `declaring` binds its name to.
    /// A function has one declaring module, so its address keys the body.
    fn body(
        &mut self,
        function: &'m CompiledFunction,
        declaring: &ModuleContext<'_>,
    ) -> Rc<FunctionBody> {
        Rc::clone(
            self.bodies
                .entry(ByAddress(function))
                .or_insert_with(|| Rc::new(FunctionBody::of(named_in(function, declaring)))),
        )
    }

    /// The content of `function`, whose body is `body`, called by a unit
    /// whose reads of the instance itself are `own`.
    fn content(
        &mut self,
        function: &'m CompiledFunction,
        body: &FunctionBody,
        own: &InstanceReads<'m>,
    ) -> ContentHash {
        let conformer = own.conformer_of(function);
        let key = (
            ByAddress(function),
            conformer
                .as_ref()
                .map(|conformer| ByAddress(conformer.template)),
        );
        *self
            .contents
            .entry(key)
            .or_insert_with(|| body.content(&InstanceReads::in_body(function, conformer)))
    }
}

/// A reference compared and hashed by the address it holds: each function and
/// template of the program is one value, borrowed for the whole lowering.
struct ByAddress<'m, T>(&'m T);

impl<T> Clone for ByAddress<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ByAddress<'_, T> {}

impl<T> PartialEq for ByAddress<'_, T> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl<T> Eq for ByAddress<'_, T> {}

impl<T> Hash for ByAddress<'_, T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.0, state);
    }
}

/// The functions a unit reaches, each folded once, at its first call.
struct Callees<'s, 'p, 'm> {
    modules: &'s ModuleSet<'p, 'm>,
    /// The unit's reads of the instance itself.
    own: &'s InstanceReads<'m>,
    functions: &'s mut FunctionContents<'m>,
    folded: HashSet<ByAddress<'m, CompiledFunction>>,
    contents: Vec<ContentHash>,
    reached: Vec<Reached<'p, 'm>>,
    unresolved_call: Option<String>,
}

impl<'p, 'm> Callees<'_, 'p, 'm> {
    /// Fold each function `expr`, written in `module`'s text, calls, and
    /// those its body reaches in turn, noting the first call left unresolved.
    fn visit(&mut self, expr: &CompiledExpr, module: &'p ModuleContext<'m>) {
        if let CompiledExprKind::FunctionCall { function, .. } = &expr.kind
            && self.unresolved_call.is_none()
            && !is_known_builtin(&function.name)
            && !self
                .modules
                .functions_called(module, &function.name)
                .is_empty()
        {
            self.unresolved_call = Some(function.name.clone());
        }
        if let CompiledExprKind::UserFunctionCall { callee, .. } = &expr.kind {
            for (function, declaring) in self.modules.functions_called(module, callee.name()) {
                if !self.folded.insert(ByAddress(function)) {
                    continue;
                }
                self.reached.push((function, declaring));
                let body = self.functions.body(function, declaring);
                self.contents
                    .push(self.functions.content(function, &body, self.own));
                for written in body.expressions() {
                    self.visit(written, declaring);
                }
            }
        }
        expr.for_each_child(&mut |child| self.visit(child, module));
    }
}

/// A function's compiled text, by meaning: its parameters' defaults, its let
/// bindings and its result.
struct FunctionBody {
    defaults: Vec<Option<CompiledExpr>>,
    lets: Vec<(String, CompiledExpr)>,
    result: CompiledExpr,
}

impl FunctionBody {
    fn of(function: CompiledFunction) -> Self {
        let CompiledFunction {
            param_defaults,
            body,
            ..
        } = function;
        Self {
            defaults: param_defaults
                .into_iter()
                .map(|default| default.map(without_copied_members))
                .collect(),
            lets: body
                .let_bindings
                .into_iter()
                .map(|(name, value)| (name, without_copied_members(value)))
                .collect(),
            result: without_copied_members(body.result_expr),
        }
    }

    /// The body's content, its reads of the instance `own` names hashed by
    /// meaning.
    fn content(&self, own: &InstanceReads<'_>) -> ContentHash {
        let hash = |expr: &CompiledExpr| own.by_meaning(expr.clone()).content_hash;
        let defaults = self.defaults.iter().map(|default| match default {
            Some(expr) => ContentHash::of_u64(1).combine(hash(expr)),
            None => ContentHash::of_u64(0),
        });
        let lets = self
            .lets
            .iter()
            .map(|(name, value)| ContentHash::of_str(name).combine(hash(value)));
        ContentHash::combine_all([
            ContentHash::combine_all(defaults),
            ContentHash::combine_all(lets),
            hash(&self.result),
        ])
    }

    fn expressions(&self) -> impl Iterator<Item = &CompiledExpr> {
        self.defaults
            .iter()
            .flatten()
            .chain(self.lets.iter().map(|(_, value)| value))
            .chain([&self.result])
    }
}

/// `expr` with each constructor in it without the existing compile's copy of
/// the constructed definition's members (its defaults, lets and geometry
/// lets), which the new mode's constructor does not carry, and every hash
/// rebuilt. So editing a definition's default changes that default's unit,
/// not a function that constructs the definition.
fn without_copied_members(mut expr: CompiledExpr) -> CompiledExpr {
    drop_copied_members(&mut expr);
    expr.map_value_refs(&mut |id| id)
}

fn drop_copied_members(expr: &mut CompiledExpr) {
    if let CompiledExprKind::StructureInstanceCtor {
        defaults,
        lets,
        geometry_lets,
        ..
    } = &mut expr.kind
    {
        defaults.clear();
        lets.clear();
        geometry_lets.clear();
    }
    expr.for_each_child_mut(&mut drop_copied_members);
}

/// `expr` with each meta read in it, by meaning, the string literal the meta
/// block of `instance`'s definition gives its key, and every hash rebuilt. A
/// meta read names the definition whose block it reads; by meaning it is a
/// compile-time string. The template is looked up only when `expr` reads
/// meta, since a purpose, whose body reads none, has no template.
///
/// Every meta read the second output lowers reads the block of its unit's
/// instance: an own unit and an inherited member compile in the scope of
/// that definition, a specialisation keeps its generic's name, and braces and
/// a purpose's body refuse a meta read. So a read naming another definition,
/// or a key the block lacks, is a defect of this crate, and panics.
fn meta_reads_by_meaning(
    expr: &CompiledExpr,
    instance: &DefinitionName,
    modules: &ModuleSet<'_, '_>,
) -> CompiledExpr {
    if !reads_meta(expr) {
        return expr.clone();
    }
    let template = template_of(instance, modules);
    let mut expr = expr.clone();
    meta_reads_to_literals(&mut expr, template, instance);
    expr.map_value_refs(&mut |id| id)
}

/// Whether a meta read occurs anywhere in `expr`, stopping at the first.
fn reads_meta(expr: &CompiledExpr) -> bool {
    fn visit(expr: &CompiledExpr) -> ControlFlow<()> {
        if matches!(expr.kind, CompiledExprKind::MetaAccess { .. }) {
            return ControlFlow::Break(());
        }
        expr.try_for_each_child(&mut visit)
    }
    visit(expr).is_break()
}

fn meta_reads_to_literals(
    expr: &mut CompiledExpr,
    template: &TopologyTemplate,
    instance: &DefinitionName,
) {
    if let CompiledExprKind::MetaAccess { entity, key } = &expr.kind {
        let value = template
            .meta
            .get(key)
            .filter(|_| *entity == template.name)
            .unwrap_or_else(|| {
                panic!(
                    "a meta read in a unit of `{}` reads that definition's own meta block \
                     (`{}`), which gives the key: it reads `{entity}.{key}`",
                    instance.name().as_str(),
                    template.name,
                )
            });
        *expr = CompiledExpr::literal(Value::String(value.clone()), Type::String);
        return;
    }
    expr.for_each_child_mut(&mut |child| meta_reads_to_literals(child, template, instance));
}

/// The reads of the instance itself in one expression, each with the
/// template of the definition it is an instance of. Such a read is typed by
/// that definition, and a trait call dispatched on it is named by the
/// conformer's symbol; by meaning, neither names the definition.
struct InstanceReads<'m> {
    reads: Vec<(ValueCellId, &'m TopologyTemplate)>,
    /// In a per-conformer function's body, the ids minted in its symbol.
    minted: Option<MintedIds>,
}

/// The ids of a per-conformer function's parameters and lets, minted in its
/// symbol, which names the conformer, and the entity they have by meaning.
struct MintedIds {
    symbol: String,
    by_meaning: String,
}

/// The definition a trait call is dispatched on, by its template, and the
/// call's name by meaning ([`dispatched_by_meaning`]).
struct Conformer<'m> {
    template: &'m TopologyTemplate,
    by_meaning: String,
}

impl<'m> InstanceReads<'m> {
    /// The reads of a unit whose roots are `roots`: each reference that reads
    /// the value of the instance the unit is about, or in a sub's braces of
    /// the writer, its one step `/as-value`. Their ids are local to the unit
    /// already.
    fn of_unit(
        references: &ReferenceTable,
        roots: &Roots<'_>,
        modules: &ModuleSet<'_, 'm>,
    ) -> Self {
        let reads = references
            .iter()
            .filter(|reference| {
                reference.steps == [PathStep::AsValue]
                    && matches!(reference.read, ReferenceRead::Value)
            })
            .filter_map(|reference| {
                let definition = match &reference.root {
                    ReferenceRoot::Instance => roots.instance,
                    ReferenceRoot::Writer => roots.writer?,
                    ReferenceRoot::Element => match roots.element? {
                        ElementOf::Instance(definition) => definition,
                        ElementOf::Value(_) => return None,
                    },
                    ReferenceRoot::Subject(name) => roots.subjects.get(name.as_str())?,
                };
                Some((reference.id.clone(), template_of(definition, modules)))
            })
            .collect();
        Self {
            reads,
            minted: None,
        }
    }

    /// The conformer a call of `function` is dispatched on, when `function`
    /// is the per-conformer function of a trait call dispatched on one of
    /// these reads.
    fn conformer_of(&self, function: &CompiledFunction) -> Option<Conformer<'m>> {
        self.reads.iter().find_map(|(_, template)| {
            dispatched_by_meaning(template, &function.name).map(|by_meaning| Conformer {
                template,
                by_meaning,
            })
        })
    }

    /// The reads of its `self` parameter in `function`'s body, when a call of
    /// it is dispatched on an instance of `conformer`; else none. Every
    /// parameter's and let's id in such a body is minted in the function's
    /// own symbol, so each is renamed.
    fn in_body(function: &CompiledFunction, conformer: Option<Conformer<'m>>) -> Self {
        match conformer {
            Some(Conformer {
                template,
                by_meaning,
            }) => InstanceReads {
                reads: vec![(ValueCellId::new(&function.name, "self"), template)],
                minted: Some(MintedIds {
                    symbol: function.name.clone(),
                    by_meaning,
                }),
            },
            None => InstanceReads {
                reads: Vec::new(),
                minted: None,
            },
        }
    }

    fn template(&self, id: &ValueCellId) -> Option<&'m TopologyTemplate> {
        self.reads
            .iter()
            .find(|(read, _)| read == id)
            .map(|(_, template)| *template)
    }

    /// `expr` by meaning: each read of the instance typed as [`self_type`],
    /// each trait call dispatched on one named by [`dispatched_by_meaning`],
    /// and every hash rebuilt.
    fn by_meaning(&self, mut expr: CompiledExpr) -> CompiledExpr {
        if self.reads.is_empty() {
            return expr;
        }
        self.retype(&mut expr);
        expr.map_value_refs(&mut |id| match &self.minted {
            Some(minted) if id.entity == minted.symbol => {
                ValueCellId::new(&minted.by_meaning, &id.member)
            }
            _ => id,
        })
    }

    fn retype(&self, expr: &mut CompiledExpr) {
        match &mut expr.kind {
            CompiledExprKind::ValueRef(id) if self.template(id).is_some() => {
                expr.result_type = self_type();
            }
            CompiledExprKind::UserFunctionCall { callee, args } => {
                let receiver = args.first().and_then(|receiver| match &receiver.kind {
                    CompiledExprKind::ValueRef(id) => self.template(id),
                    _ => None,
                });
                if let Some(name) =
                    receiver.and_then(|template| dispatched_by_meaning(template, callee.name()))
                {
                    // By meaning: the trait call with no conformer, its
                    // receiver typed as the instance itself; the module stays.
                    callee.def.name = name;
                    if let Some(receiver) = callee.params.first_mut() {
                        *receiver = self_type();
                    }
                }
            }
            _ => {}
        }
        expr.for_each_child_mut(&mut |child| self.retype(child));
    }
}

/// The type a read of the instance itself has by meaning: `self` is a
/// keyword, so it names no definition.
fn self_type() -> Type {
    Type::StructureRef("self".to_string())
}

/// The name, by meaning, of a call of `symbol` dispatched on an instance of
/// `template`'s definition, when `symbol` is the per-conformer symbol of one
/// of its instance associated functions: its trait and function, with no
/// conformer. The form is no function's name, so it is no call's either.
fn dispatched_by_meaning(template: &TopologyTemplate, symbol: &str) -> Option<String> {
    template
        .assoc_fns
        .iter()
        .find(|assoc_fn| assoc_fn_symbol(&template.name, assoc_fn) == symbol)
        .map(|assoc_fn| format!("self.({}::{})", assoc_fn.trait_name, assoc_fn.fn_name))
}

/// The existing compile's template of `definition`.
fn template_of<'m>(
    definition: &DefinitionName,
    modules: &ModuleSet<'_, 'm>,
) -> &'m TopologyTemplate {
    modules
        .module(definition.module())
        .and_then(|module| module.own_template(definition.name().as_str()))
        .unwrap_or_else(|| {
            panic!(
                "the definition `{}` has a template in a module of the program",
                definition.name().as_str()
            )
        })
}

fn reference_content(reference: &Reference) -> ContentHash {
    let Reference {
        id,
        root,
        steps,
        read,
    } = reference;
    ContentHash::combine_all([
        id_content(id),
        root_content(root),
        read_content(read),
        steps_content(steps),
    ])
}

fn id_content(id: &ValueCellId) -> ContentHash {
    ContentHash::of_str(&id.entity).combine(ContentHash::of_str(&id.member))
}

fn root_content(root: &ReferenceRoot) -> ContentHash {
    match root {
        ReferenceRoot::Instance => ContentHash::of_u64(0),
        ReferenceRoot::Writer => ContentHash::of_u64(1),
        ReferenceRoot::Element => ContentHash::of_u64(3),
        ReferenceRoot::Subject(name) => {
            ContentHash::of_u64(4).combine(ContentHash::of_str(name.as_str()))
        }
    }
}

fn read_content(read: &ReferenceRead) -> ContentHash {
    match read {
        ReferenceRead::Value => ContentHash::of_u64(0),
        ReferenceRead::Presence => ContentHash::of_u64(1),
        ReferenceRead::Query(query) => {
            ContentHash::of_u64(2).combine(ContentHash::of_u64(match query {
                InstanceQuery::Children => 0,
                InstanceQuery::Members => 1,
                InstanceQuery::Descendants => 2,
            }))
        }
        ReferenceRead::ArgumentUnknown { parameter } => {
            ContentHash::of_u64(3).combine(ContentHash::of_str(parameter.as_str()))
        }
    }
}

/// The steps through the one text form of a path, after a fixed root.
fn steps_content(steps: &[PathStep]) -> ContentHash {
    let root = DefinitionName::new(
        None,
        PathName::new("unit").unwrap_or_else(|e| panic!("`unit` is an identifier: {e:?}")),
    );
    let path = InstancePath::from_steps(root, steps.to_vec()).unwrap_or_else(|e| {
        panic!("a typed reference opens a value only before a member: {steps:?}: {e:?}")
    });
    ContentHash::of_str(&path.to_string())
}
