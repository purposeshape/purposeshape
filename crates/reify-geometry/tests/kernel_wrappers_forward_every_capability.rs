//! INV-GEO-5: a delegating `GeometryKernel` wrapper forwards every
//! capability to the field it forwards its core methods to.
//!
//! Two halves, both syntactic:
//! - The trait shape: `trait GeometryKernel` gives no default body to a core
//!   method or a capability accessor, so a kernel that omits one does not
//!   compile, and its defaulted flat capability methods are exactly the
//!   shrinking `FLAT_CAPABILITY_METHODS` list.
//! - The delegation lint: every `impl GeometryKernel for` in the workspace
//!   whose `execute`, `query`, `export` and `tessellate` call through to one
//!   field `f` serves its accessors from `f`, by
//!   `forward_kernel_capabilities!(f)` or by a hand-written single-call
//!   forward, unless the accessor is masked by a counted
//!   `/// INV-GEO-5 masked: <reason>` doc line. Its `reset`, if it resets any
//!   field, resets `f` too.
//!
//! The lint walks items by hand rather than with `syn::visit`: enabling
//! syn's `visit` feature would split the target-side syn build from the
//! `--workspace` feature union (crates/workspace-feature-union).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use reify_ir::KernelCapability;
use reify_test_support::workspace_root::workspace_root;
use strum::IntoEnumIterator;
use syn::{Block, Expr, ImplItem, Item, ItemImpl, Pat, Stmt, TraitItem};

/// The `GeometryKernel` methods every kernel implements itself.
const CORE_METHODS: [&str; 5] = ["execute", "query", "export", "tessellate", RESET];

/// The core method that does not pick the delegate field: helper fields
/// (counters, caches) have a `reset` of their own, which a wrapper's `reset`
/// may call beside the delegate's.
const RESET: &str = "reset";

/// The flat capability methods that still carry a trait default. Shrinking:
/// ε₃ #8967, ε₄ #8968 and ε₅ #8969 remove its members, and with them the
/// method from the trait.
const FLAT_CAPABILITY_METHODS: [&str; 25] = [
    "execute_with_history",
    "execute_with_history_controlled",
    "release",
    "query_many",
    "export_with_options",
    "tessellate_with_topology",
    "extract_edges",
    "extract_faces",
    "extract_vertices",
    "densify_grid_to_sampled",
    "execute_split",
    "make_compound",
    "ingest_mesh",
    "ingest_mesh_at_resolution",
    "register_mesh_handle",
    "ingest_dense_sdf",
    "measure_mesh_deviation",
    "volume_mesh",
    "mesh_surface_to_volume",
    "mesh_surface_to_volume_attributed",
    "store_volume_mesh",
    "closest_point_on_shape",
    "vertex_point",
    "realize_mesh_from_voxel",
    "surface_options_content_hash",
];

/// How many delegating-wrapper accessors may be masked workspace-wide.
const MASKED_ACCESSOR_CEILING: usize = 0;

const MASK_PREFIX: &str = "INV-GEO-5 masked:";
const KERNEL_TRAIT: &str = "GeometryKernel";
const KERNEL_TRAIT_PATH: &str = "crates/reify-ir/src/geometry/kernel.rs";
const FORWARD_MACRO: &str = "forward_kernel_capabilities";
const NO_CAPABILITIES_MACRO: &str = "no_kernel_capabilities";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Finding {
    /// A core method or capability accessor of the trait has a default body.
    DefaultBody { item: String },
    /// A defaulted flat method of the trait is not on the shrinking list.
    UnlistedFlatMethod { method: String },
    /// A listed flat method is no longer declared by the trait.
    ListedFlatMethodAbsent { method: String },
    /// A core method is not declared by the trait.
    CoreMethodAbsent { method: String },
    /// The core methods call through to more than one field: the core
    /// methods other than `reset` disagree, or `reset` resets fields but not
    /// the delegate.
    SeveralDelegateFields {
        impl_type: String,
        fields: BTreeSet<String>,
    },
    /// `forward_kernel_capabilities!` names a field other than the delegate.
    ForwardsOtherField {
        impl_type: String,
        forwarded: String,
        field: String,
    },
    /// A delegating impl claims to serve no capability.
    NoCapabilitiesOnDelegator { impl_type: String, field: String },
    /// A delegating impl's accessor is missing, or does not forward to the
    /// delegate field.
    AccessorNotForwarded {
        impl_type: String,
        accessor: String,
        field: String,
    },
    /// A masked accessor states no reason.
    MaskWithoutReason { impl_type: String, accessor: String },
}

#[derive(Debug, Default)]
struct FileScan {
    findings: Vec<Finding>,
    /// (impl self-type's last segment, delegate field) per delegating impl.
    delegators: Vec<(String, String)>,
    masked: usize,
    impls_seen: usize,
}

// ---------------------------------------------------------------------------
// Trait shape

fn kernel_trait(trait_src: &str) -> syn::ItemTrait {
    let file = syn::parse_file(trait_src).expect("trait source must parse as Rust");
    file.items
        .into_iter()
        .find_map(|item| match item {
            Item::Trait(t) if t.ident == KERNEL_TRAIT => Some(t),
            _ => None,
        })
        .expect("the trait source defines no `trait GeometryKernel`")
}

fn trait_fns(t: &syn::ItemTrait) -> impl Iterator<Item = &syn::TraitItemFn> {
    t.items.iter().filter_map(|item| match item {
        TraitItem::Fn(f) => Some(f),
        _ => None,
    })
}

/// A capability accessor returns `Option<&dyn _>` or `Option<&mut dyn _>`.
fn is_accessor(sig: &syn::Signature) -> bool {
    let syn::ReturnType::Type(_, ty) = &sig.output else {
        return false;
    };
    let syn::Type::Path(path) = ty.as_ref() else {
        return false;
    };
    let Some(last) = path.path.segments.last() else {
        return false;
    };
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return false;
    };
    last.ident == "Option"
        && args.args.len() == 1
        && matches!(
            args.args.first(),
            Some(syn::GenericArgument::Type(syn::Type::Reference(r)))
                if matches!(r.elem.as_ref(), syn::Type::TraitObject(_))
        )
}

/// The capability accessors `trait GeometryKernel` in `trait_src` declares.
fn trait_accessor_names(trait_src: &str) -> Vec<String> {
    trait_fns(&kernel_trait(trait_src))
        .filter(|f| is_accessor(&f.sig))
        .map(|f| f.sig.ident.to_string())
        .collect()
}

fn trait_shape_findings(trait_src: &str, flat_list: &[&str]) -> Vec<Finding> {
    let t = kernel_trait(trait_src);
    let mut findings = Vec::new();
    let mut declared = BTreeSet::new();
    for f in trait_fns(&t) {
        let name = f.sig.ident.to_string();
        let required = CORE_METHODS.contains(&name.as_str()) || is_accessor(&f.sig);
        if required && f.default.is_some() {
            findings.push(Finding::DefaultBody { item: name.clone() });
        }
        if !required && !flat_list.contains(&name.as_str()) {
            findings.push(Finding::UnlistedFlatMethod {
                method: name.clone(),
            });
        }
        declared.insert(name);
    }
    for listed in flat_list.iter().filter(|m| !declared.contains(**m)) {
        findings.push(Finding::ListedFlatMethodAbsent {
            method: listed.to_string(),
        });
    }
    for core in CORE_METHODS.iter().filter(|m| !declared.contains(**m)) {
        findings.push(Finding::CoreMethodAbsent {
            method: core.to_string(),
        });
    }
    findings
}

// ---------------------------------------------------------------------------
// Finding every `impl GeometryKernel for`: file items, inline mod contents,
// and the statements of fn bodies and the blocks they open.

fn kernel_impls_in_items<'a>(items: &'a [Item], out: &mut Vec<&'a ItemImpl>) {
    for item in items {
        kernel_impls_in_item(item, out);
    }
}

fn kernel_impls_in_item<'a>(item: &'a Item, out: &mut Vec<&'a ItemImpl>) {
    match item {
        Item::Impl(imp) => {
            let implements_kernel = imp
                .trait_
                .as_ref()
                .and_then(|(_, path, _)| path.segments.last())
                .is_some_and(|seg| seg.ident == KERNEL_TRAIT);
            if implements_kernel {
                out.push(imp);
            }
            for impl_item in &imp.items {
                if let ImplItem::Fn(f) = impl_item {
                    kernel_impls_in_block(&f.block, out);
                }
            }
        }
        Item::Mod(m) => {
            if let Some((_, items)) = &m.content {
                kernel_impls_in_items(items, out);
            }
        }
        Item::Fn(f) => kernel_impls_in_block(&f.block, out),
        Item::Trait(t) => {
            for f in trait_fns(t) {
                if let Some(block) = &f.default {
                    kernel_impls_in_block(block, out);
                }
            }
        }
        _ => {}
    }
}

fn kernel_impls_in_block<'a>(block: &'a Block, out: &mut Vec<&'a ItemImpl>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Item(item) => kernel_impls_in_item(item, out),
            Stmt::Local(local) => {
                if let Some(init) = &local.init {
                    kernel_impls_in_expr(&init.expr, out);
                }
            }
            Stmt::Expr(e, _) => kernel_impls_in_expr(e, out),
            Stmt::Macro(_) => {}
        }
    }
}

fn kernel_impls_in_expr<'a>(e: &'a Expr, out: &mut Vec<&'a ItemImpl>) {
    match e {
        Expr::Block(b) => kernel_impls_in_block(&b.block, out),
        Expr::Unsafe(u) => kernel_impls_in_block(&u.block, out),
        Expr::Async(a) => kernel_impls_in_block(&a.block, out),
        Expr::Loop(l) => kernel_impls_in_block(&l.body, out),
        Expr::While(w) => kernel_impls_in_block(&w.body, out),
        Expr::ForLoop(f) => kernel_impls_in_block(&f.body, out),
        Expr::Closure(c) => kernel_impls_in_expr(&c.body, out),
        Expr::If(i) => {
            kernel_impls_in_block(&i.then_branch, out);
            if let Some((_, otherwise)) = &i.else_branch {
                kernel_impls_in_expr(otherwise, out);
            }
        }
        Expr::Match(m) => {
            for arm in &m.arms {
                kernel_impls_in_expr(&arm.body, out);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Which `self` field an expression is rooted at

/// A local's name and the expression it was bound from: a `let`
/// initializer, or the scrutinee of the `match` / `if let` / `for` binding it.
type Bindings<'a> = Vec<(String, &'a Expr)>;

fn is_self(e: &Expr) -> bool {
    matches!(e, Expr::Path(p) if p.path.is_ident("self"))
}

fn member_name(member: &syn::Member) -> String {
    match member {
        syn::Member::Named(ident) => ident.to_string(),
        syn::Member::Unnamed(index) => index.index.to_string(),
    }
}

/// The field `f` of the first `self.f` reached by walking down method-call
/// receivers, `?`, `*`, `&`, parens and field accesses; a local is followed
/// to the expression it was bound from.
fn root_field(e: &Expr, bindings: &[(String, &Expr)]) -> Option<String> {
    match e {
        Expr::MethodCall(m) => root_field(&m.receiver, bindings),
        Expr::Try(t) => root_field(&t.expr, bindings),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => root_field(&u.expr, bindings),
        Expr::Reference(r) => root_field(&r.expr, bindings),
        Expr::Paren(p) => root_field(&p.expr, bindings),
        Expr::Group(g) => root_field(&g.expr, bindings),
        Expr::Field(f) if is_self(&f.base) => Some(member_name(&f.member)),
        Expr::Field(f) => root_field(&f.base, bindings),
        Expr::Path(p) => {
            let local = p.path.get_ident()?.to_string();
            let at = bindings.iter().rposition(|(name, _)| *name == local)?;
            root_field(bindings[at].1, &bindings[..at])
        }
        _ => None,
    }
}

fn pat_idents(pat: &Pat, out: &mut Vec<String>) {
    match pat {
        Pat::Ident(p) => {
            out.push(p.ident.to_string());
            if let Some((_, sub)) = &p.subpat {
                pat_idents(sub, out);
            }
        }
        Pat::Tuple(t) => t.elems.iter().for_each(|p| pat_idents(p, out)),
        Pat::TupleStruct(t) => t.elems.iter().for_each(|p| pat_idents(p, out)),
        Pat::Struct(s) => s.fields.iter().for_each(|f| pat_idents(&f.pat, out)),
        Pat::Slice(s) => s.elems.iter().for_each(|p| pat_idents(p, out)),
        Pat::Or(o) => o.cases.iter().for_each(|p| pat_idents(p, out)),
        Pat::Reference(r) => pat_idents(&r.pat, out),
        Pat::Paren(p) => pat_idents(&p.pat, out),
        Pat::Type(t) => pat_idents(&t.pat, out),
        _ => {}
    }
}

/// The `self` fields every call named `method` in a fn body is rooted at,
/// through its receiver (`x.method(..)`) or its first argument
/// (`Path::method(x, ..)`).
struct CallRoots<'a> {
    method: &'a str,
    bindings: Bindings<'a>,
    fields: BTreeSet<String>,
}

impl<'a> CallRoots<'a> {
    fn of(method: &'a str, body: &'a Block) -> BTreeSet<String> {
        let mut roots = CallRoots {
            method,
            bindings: Vec::new(),
            fields: BTreeSet::new(),
        };
        roots.block(body);
        roots.fields
    }

    fn record(&mut self, e: &Expr) {
        if let Some(field) = root_field(e, &self.bindings) {
            self.fields.insert(field);
        }
    }

    fn bind(&mut self, pat: &Pat, value: &'a Expr) {
        let mut names = Vec::new();
        pat_idents(pat, &mut names);
        self.bindings
            .extend(names.into_iter().map(|name| (name, value)));
    }

    fn block(&mut self, block: &'a Block) {
        let scope = self.bindings.len();
        for stmt in &block.stmts {
            match stmt {
                Stmt::Local(local) => {
                    if let Some(init) = &local.init {
                        self.expr(&init.expr);
                        if let Some((_, diverge)) = &init.diverge {
                            self.expr(diverge);
                        }
                        self.bind(&local.pat, &init.expr);
                    }
                }
                Stmt::Expr(e, _) => self.expr(e),
                Stmt::Item(_) | Stmt::Macro(_) => {}
            }
        }
        self.bindings.truncate(scope);
    }

    /// An `if` / `while` condition: its `let` patterns bind for the body.
    fn condition(&mut self, cond: &'a Expr) {
        match cond {
            Expr::Let(l) => {
                self.expr(&l.expr);
                self.bind(&l.pat, &l.expr);
            }
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => {
                self.condition(&b.left);
                self.condition(&b.right);
            }
            other => self.expr(other),
        }
    }

    fn exprs(&mut self, exprs: impl IntoIterator<Item = &'a Expr>) {
        exprs.into_iter().for_each(|e| self.expr(e));
    }

    fn expr(&mut self, e: &'a Expr) {
        match e {
            Expr::MethodCall(m) => {
                if m.method == self.method {
                    self.record(&m.receiver);
                }
                self.expr(&m.receiver);
                self.exprs(&m.args);
            }
            Expr::Call(c) => {
                let named = matches!(c.func.as_ref(), Expr::Path(p)
                    if p.path.segments.last().is_some_and(|s| s.ident == self.method));
                if let Some(first) = c.args.first().filter(|_| named) {
                    self.record(first);
                }
                self.expr(&c.func);
                self.exprs(&c.args);
            }
            Expr::Match(m) => {
                self.expr(&m.expr);
                for arm in &m.arms {
                    let scope = self.bindings.len();
                    self.bind(&arm.pat, &m.expr);
                    if let Some((_, guard)) = &arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&arm.body);
                    self.bindings.truncate(scope);
                }
            }
            Expr::If(i) => {
                let scope = self.bindings.len();
                self.condition(&i.cond);
                self.block(&i.then_branch);
                self.bindings.truncate(scope);
                if let Some((_, otherwise)) = &i.else_branch {
                    self.expr(otherwise);
                }
            }
            Expr::While(w) => {
                let scope = self.bindings.len();
                self.condition(&w.cond);
                self.block(&w.body);
                self.bindings.truncate(scope);
            }
            Expr::ForLoop(f) => {
                self.expr(&f.expr);
                let scope = self.bindings.len();
                self.bind(&f.pat, &f.expr);
                self.block(&f.body);
                self.bindings.truncate(scope);
            }
            Expr::Let(l) => self.expr(&l.expr),
            Expr::Block(b) => self.block(&b.block),
            Expr::Unsafe(u) => self.block(&u.block),
            Expr::Loop(l) => self.block(&l.body),
            Expr::Async(a) => self.block(&a.block),
            Expr::TryBlock(t) => self.block(&t.block),
            Expr::Const(c) => self.block(&c.block),
            Expr::Closure(c) => self.expr(&c.body),
            Expr::Try(t) => self.expr(&t.expr),
            Expr::Await(a) => self.expr(&a.base),
            Expr::Field(f) => self.expr(&f.base),
            Expr::Paren(p) => self.expr(&p.expr),
            Expr::Group(g) => self.expr(&g.expr),
            Expr::Reference(r) => self.expr(&r.expr),
            Expr::Unary(u) => self.expr(&u.expr),
            Expr::Cast(c) => self.expr(&c.expr),
            Expr::Repeat(r) => self.expr(&r.expr),
            Expr::Binary(b) => self.exprs([b.left.as_ref(), b.right.as_ref()]),
            Expr::Assign(a) => self.exprs([a.left.as_ref(), a.right.as_ref()]),
            Expr::Index(i) => self.exprs([i.expr.as_ref(), i.index.as_ref()]),
            Expr::Tuple(t) => self.exprs(&t.elems),
            Expr::Array(a) => self.exprs(&a.elems),
            Expr::Struct(s) => {
                self.exprs(s.fields.iter().map(|f| &f.expr));
                self.exprs(s.rest.as_deref());
            }
            Expr::Range(r) => self.exprs(r.start.as_deref().into_iter().chain(r.end.as_deref())),
            Expr::Return(r) => self.exprs(r.expr.as_deref()),
            Expr::Break(b) => self.exprs(b.expr.as_deref()),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// The delegation lint

fn impl_type_name(imp: &ItemImpl) -> String {
    match imp.self_ty.as_ref() {
        syn::Type::Path(p) => p
            .path
            .segments
            .last()
            .map(|seg| seg.ident.to_string())
            .unwrap_or_default(),
        _ => "<non-path self type>".to_string(),
    }
}

fn impl_fns(imp: &ItemImpl) -> impl Iterator<Item = &syn::ImplItemFn> {
    imp.items.iter().filter_map(|item| match item {
        ImplItem::Fn(f) => Some(f),
        _ => None,
    })
}

fn impl_macros<'a>(imp: &'a ItemImpl, name: &'a str) -> impl Iterator<Item = &'a syn::Macro> {
    imp.items.iter().filter_map(move |item| match item {
        ImplItem::Macro(m) if m.mac.path.segments.last().is_some_and(|s| s.ident == name) => {
            Some(&m.mac)
        }
        _ => None,
    })
}

/// The `self` fields the impl's core methods chosen by `pick` call their own
/// name through.
fn core_call_fields(imp: &ItemImpl, pick: impl Fn(&str) -> bool) -> BTreeSet<String> {
    impl_fns(imp)
        .map(|f| (f, f.sig.ident.to_string()))
        .filter(|(_, method)| CORE_METHODS.contains(&method.as_str()) && pick(method))
        .flat_map(|(f, method)| CallRoots::of(&method, &f.block))
        .collect()
}

/// Where an impl's core methods send their calls.
enum Delegation {
    /// No core method calls through to a field.
    Absent,
    /// The core methods other than `reset` all call through to this field,
    /// and `reset` resets it or resets no field.
    To(String),
    /// The core methods call through to all of these fields.
    Split(BTreeSet<String>),
}

fn delegation(imp: &ItemImpl) -> Delegation {
    let forwarded = core_call_fields(imp, |method| method != RESET);
    if forwarded.len() > 1 {
        return Delegation::Split(forwarded);
    }
    let Some(field) = forwarded.first() else {
        return Delegation::Absent;
    };
    let reset = core_call_fields(imp, |method| method == RESET);
    if reset.is_empty() || reset.contains(field) {
        Delegation::To(field.clone())
    } else {
        Delegation::Split(&forwarded | &reset)
    }
}

/// The reason after `/// INV-GEO-5 masked:` on `f`, if it carries one.
fn mask_reason(f: &syn::ImplItemFn) -> Option<String> {
    f.attrs.iter().find_map(|attr| {
        let syn::Meta::NameValue(nv) = &attr.meta else {
            return None;
        };
        let Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(doc),
            ..
        }) = &nv.value
        else {
            return None;
        };
        let text = doc.value();
        let reason = text.trim_start().strip_prefix(MASK_PREFIX)?;
        nv.path.is_ident("doc").then(|| reason.trim().to_string())
    })
}

/// `f`'s body is one expression calling `accessor` on a receiver rooted at
/// `self.<field>`.
fn forwards_accessor(f: &syn::ImplItemFn, accessor: &str, field: &str) -> bool {
    match f.block.stmts.as_slice() {
        [Stmt::Expr(Expr::MethodCall(call), None)] => {
            call.method == accessor && root_field(&call.receiver, &[]).as_deref() == Some(field)
        }
        _ => false,
    }
}

fn check_delegator(
    imp: &ItemImpl,
    impl_type: &str,
    field: &str,
    accessors: &[String],
    scan: &mut FileScan,
) {
    let mut forward_macro_present = false;
    for mac in impl_macros(imp, FORWARD_MACRO) {
        forward_macro_present = true;
        let forwarded = mac.tokens.to_string();
        if forwarded.trim() != field {
            scan.findings.push(Finding::ForwardsOtherField {
                impl_type: impl_type.to_string(),
                forwarded,
                field: field.to_string(),
            });
        }
    }
    if impl_macros(imp, NO_CAPABILITIES_MACRO).next().is_some() {
        scan.findings.push(Finding::NoCapabilitiesOnDelegator {
            impl_type: impl_type.to_string(),
            field: field.to_string(),
        });
    }
    // A forward macro writes every accessor, whichever field it names.
    if forward_macro_present {
        return;
    }
    for accessor in accessors {
        let written = impl_fns(imp).find(|f| f.sig.ident == accessor);
        match written.map(|f| (f, mask_reason(f))) {
            Some((_, Some(reason))) if reason.is_empty() => {
                scan.findings.push(Finding::MaskWithoutReason {
                    impl_type: impl_type.to_string(),
                    accessor: accessor.clone(),
                })
            }
            Some((_, Some(_))) => scan.masked += 1,
            Some((f, None)) if forwards_accessor(f, accessor, field) => {}
            _ => scan.findings.push(Finding::AccessorNotForwarded {
                impl_type: impl_type.to_string(),
                accessor: accessor.clone(),
                field: field.to_string(),
            }),
        }
    }
}

/// The delegation lint over one file, checking each delegating impl's
/// accessors against `accessors` (the trait's).
fn delegation_findings_with(file_src: &str, accessors: &[String]) -> syn::Result<FileScan> {
    let file = syn::parse_file(file_src)?;
    let mut impls = Vec::new();
    kernel_impls_in_items(&file.items, &mut impls);
    let mut scan = FileScan {
        impls_seen: impls.len(),
        ..FileScan::default()
    };
    for imp in impls {
        let impl_type = impl_type_name(imp);
        match delegation(imp) {
            Delegation::Absent => {}
            Delegation::To(field) => {
                check_delegator(imp, &impl_type, &field, accessors, &mut scan);
                scan.delegators.push((impl_type, field));
            }
            Delegation::Split(fields) => scan
                .findings
                .push(Finding::SeveralDelegateFields { impl_type, fields }),
        }
    }
    Ok(scan)
}

fn read_source(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn kernel_trait_source() -> String {
    read_source(&workspace_root().join(KERNEL_TRAIT_PATH))
}

fn delegation_findings(file_src: &str) -> FileScan {
    let accessors = trait_accessor_names(&kernel_trait_source());
    delegation_findings_with(file_src, &accessors).expect("seed must parse as Rust")
}

fn rust_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
            .path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "target") {
                rust_files_under(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Every `.rs` under `crates/*/src` and `crates/*/tests`.
fn workspace_rust_files() -> Vec<PathBuf> {
    let crates = workspace_root().join("crates");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).expect("the workspace has a crates/ directory") {
        let crate_dir = entry.expect("crates/ entry").path();
        for sub in ["src", "tests"] {
            rust_files_under(&crate_dir.join(sub), &mut files);
        }
    }
    files.sort();
    files
}

// ---------------------------------------------------------------------------
// Seeds
//
// Each seed opens its raw string on its `impl` line: the
// `bespoke-kernel-double-*` rows of tests/infra/adoption-ratchet.manifest
// count every line that starts with `impl … GeometryKernel for` as a kernel
// double.

/// A wrapper delegating its core methods to `self.<field>`, with `accessors`
/// spliced into its impl.
fn wrapper(field: &str, accessors: &str) -> String {
    format!(
        r#"impl reify_ir::GeometryKernel for W {{
            fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {{
                self.{field}.execute(op)
            }}
            fn reset(&mut self) {{ self.{field}.reset() }}
            {accessors}
        }}
        struct W {{ {field}: Inner }}
        "#
    )
}

/// A hand-written forward of every trait accessor except `except`, each
/// calling through `receiver`.
fn hand_forwards(receiver: &str, except: &str) -> String {
    trait_accessor_names(&kernel_trait_source())
        .into_iter()
        .filter(|accessor| accessor != except)
        .map(|accessor| {
            format!(
                "fn {accessor}(&mut self) -> Option<&mut dyn Cap> {{ {receiver}.{accessor}() }}\n"
            )
        })
        .collect()
}

fn not_forwarded(accessor: &str, field: &str) -> Finding {
    Finding::AccessorNotForwarded {
        impl_type: "W".into(),
        accessor: accessor.into(),
        field: field.into(),
    }
}

const TRAIT_WITH_DEFAULTED_RESET: &str = r#"
    trait GeometryKernel {
        fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError>;
        fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError>;
        fn export(&self, h: GeometryHandleId, f: ExportFormat, w: &mut dyn Write) -> Result<(), ExportError>;
        fn tessellate(&self, h: GeometryHandleId, t: f64) -> Result<Mesh, TessError>;
        fn reset(&mut self) {}
        fn brep_probe(&self) -> Option<&dyn BRepProbe>;
    }
"#;

const TRAIT_WITH_DEFAULTED_ACCESSOR: &str = r#"
    trait GeometryKernel {
        fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError>;
        fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError>;
        fn export(&self, h: GeometryHandleId, f: ExportFormat, w: &mut dyn Write) -> Result<(), ExportError>;
        fn tessellate(&self, h: GeometryHandleId, t: f64) -> Result<Mesh, TessError>;
        fn reset(&mut self);
        fn topology_extraction(&mut self) -> Option<&mut dyn TopologyExtraction> { None }
        fn extract_edges(&mut self, h: GeometryHandleId) -> Result<Vec<GeometryHandle>, GeometryError> {
            Err(unsupported())
        }
    }
"#;

#[test]
fn seeded_trait_default_bodies_on_core_and_accessors_are_findings() {
    assert_eq!(
        trait_shape_findings(TRAIT_WITH_DEFAULTED_RESET, &[]),
        vec![Finding::DefaultBody {
            item: "reset".into()
        }],
    );
    assert_eq!(
        trait_shape_findings(TRAIT_WITH_DEFAULTED_ACCESSOR, &["extract_edges"]),
        vec![Finding::DefaultBody {
            item: "topology_extraction".into()
        }],
    );
}

#[test]
fn seeded_flat_list_drift_in_either_direction_is_a_finding() {
    let findings = trait_shape_findings(TRAIT_WITH_DEFAULTED_ACCESSOR, &["ghost_method"]);
    assert!(
        findings.contains(&Finding::UnlistedFlatMethod {
            method: "extract_edges".into()
        }),
        "{findings:?}",
    );
    assert!(
        findings.contains(&Finding::ListedFlatMethodAbsent {
            method: "ghost_method".into()
        }),
        "{findings:?}",
    );
}

#[test]
fn seeded_trait_missing_a_core_method_is_a_finding() {
    let without_reset = TRAIT_WITH_DEFAULTED_RESET.replace("fn reset(&mut self) {}", "");
    assert_eq!(
        trait_shape_findings(&without_reset, &[]),
        vec![Finding::CoreMethodAbsent {
            method: "reset".into()
        }],
    );
}

#[test]
fn seeded_required_core_and_accessors_with_listed_flat_defaults_pass() {
    let required = TRAIT_WITH_DEFAULTED_ACCESSOR.replace(
        "Option<&mut dyn TopologyExtraction> { None }",
        "Option<&mut dyn TopologyExtraction>;",
    );
    assert_eq!(trait_shape_findings(&required, &["extract_edges"]), vec![]);
    assert_eq!(trait_accessor_names(&required), vec!["topology_extraction"]);
}

#[test]
fn seeded_delegator_invoking_no_kernel_capabilities_is_a_finding() {
    let scan = delegation_findings(&wrapper("inner", "reify_ir::no_kernel_capabilities!();"));
    assert_eq!(
        scan.delegators,
        vec![("W".to_string(), "inner".to_string())]
    );
    assert!(
        scan.findings.contains(&Finding::NoCapabilitiesOnDelegator {
            impl_type: "W".into(),
            field: "inner".into()
        }),
        "{:?}",
        scan.findings,
    );
}

#[test]
fn seeded_delegator_answering_none_by_hand_is_a_finding() {
    let accessors = format!(
        "{}\nfn brep_probe(&self) -> Option<&dyn BRepProbe> {{ None }}",
        hand_forwards("self.inner", "brep_probe")
    );
    let scan = delegation_findings(&wrapper("inner", &accessors));
    assert_eq!(scan.findings, vec![not_forwarded("brep_probe", "inner")]);
}

#[test]
fn seeded_forward_macro_naming_another_field_is_a_finding() {
    let scan = delegation_findings(&wrapper(
        "inner",
        "reify_ir::forward_kernel_capabilities!(other);",
    ));
    assert_eq!(
        scan.findings,
        vec![Finding::ForwardsOtherField {
            impl_type: "W".into(),
            forwarded: "other".into(),
            field: "inner".into()
        }],
    );
}

#[test]
fn seeded_masked_accessor_with_an_empty_reason_is_a_finding() {
    let accessors = format!(
        "{}\n/// INV-GEO-5 masked:\nfn brep_probe(&self) -> Option<&dyn BRepProbe> {{ None }}",
        hand_forwards("self.inner", "brep_probe")
    );
    let scan = delegation_findings(&wrapper("inner", &accessors));
    assert_eq!(
        scan.findings,
        vec![Finding::MaskWithoutReason {
            impl_type: "W".into(),
            accessor: "brep_probe".into()
        }],
    );
    assert_eq!(scan.masked, 0);
}

#[test]
fn seeded_masked_accessor_with_a_reason_is_exempt_and_counted() {
    let accessors = format!(
        "{}\n/// INV-GEO-5 masked: the probe is the subject under test\n\
         fn brep_probe(&self) -> Option<&dyn BRepProbe> {{ None }}",
        hand_forwards("self.inner", "brep_probe")
    );
    let scan = delegation_findings(&wrapper("inner", &accessors));
    assert_eq!(scan.findings, vec![]);
    assert_eq!(scan.masked, 1);
}

#[test]
fn seeded_delegator_nested_in_a_test_fn_in_an_inline_mod_is_found() {
    let nested = format!(
        "mod tests {{\n    #[test]\n    fn wrapped() {{\n        if true {{ {} }}\n    }}\n}}",
        wrapper("inner", "")
    );
    let scan = delegation_findings(&nested);
    assert_eq!(scan.impls_seen, 1);
    assert_eq!(
        scan.delegators,
        vec![("W".to_string(), "inner".to_string())]
    );
    assert!(
        scan.findings
            .contains(&not_forwarded("brep_probe", "inner")),
        "{:?}",
        scan.findings,
    );
}

#[test]
fn seeded_holder_shaped_hand_forwarding_through_a_match_binding_delegates_to_kernel() {
    let holder = format!(
        r#"impl GeometryKernel for Holder {{
            fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {{
                match self.kernel.as_mut() {{
                    Some(k) => k.execute(op),
                    None => Err(no_kernel()),
                }}
            }}
            fn reset(&mut self) {{
                if let Some(k) = self.kernel.as_mut() {{
                    k.reset();
                }}
            }}
            {}
        }}
        "#,
        hand_forwards("self.kernel.as_deref_mut()?", "")
    );
    let scan = delegation_findings(&holder);
    assert_eq!(
        scan.delegators,
        vec![("Holder".to_string(), "kernel".to_string())]
    );
    assert_eq!(scan.findings, vec![]);
}

fn split_across(fields: [&str; 2]) -> Finding {
    Finding::SeveralDelegateFields {
        impl_type: "W".into(),
        fields: fields.map(String::from).into(),
    }
}

#[test]
fn seeded_core_methods_split_across_two_fields_are_a_finding() {
    let execute_and_reset = delegation_findings(
        r#"impl GeometryKernel for W {
            fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                self.a.execute(op)
            }
            fn reset(&mut self) { self.b.reset() }
            reify_ir::forward_kernel_capabilities!(a);
        }
        "#,
    );
    assert_eq!(execute_and_reset.delegators, vec![]);
    assert_eq!(execute_and_reset.findings, vec![split_across(["a", "b"])]);

    let execute_and_query = delegation_findings(
        r#"impl GeometryKernel for W {
            fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                self.a.execute(op)
            }
            fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
                self.b.query(query)
            }
            fn reset(&mut self) {}
            reify_ir::forward_kernel_capabilities!(a);
        }
        "#,
    );
    assert_eq!(execute_and_query.delegators, vec![]);
    assert_eq!(execute_and_query.findings, vec![split_across(["a", "b"])]);
}

#[test]
fn seeded_path_call_forwarding_delegates_to_its_first_argument_field() {
    let scan = delegation_findings(
        r#"impl GeometryKernel for W {
            fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                GeometryKernel::execute(&mut self.inner, op)
            }
            fn reset(&mut self) {}
            reify_ir::forward_kernel_capabilities!(inner);
        }
        "#,
    );
    assert_eq!(
        scan.delegators,
        vec![("W".to_string(), "inner".to_string())]
    );
    assert_eq!(scan.findings, vec![]);
}

#[test]
fn seeded_forwarding_through_a_let_bound_local_delegates_to_its_field() {
    let scan = delegation_findings(
        r#"impl GeometryKernel for W {
            fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                let k = &mut self.inner;
                k.execute(op)
            }
            fn reset(&mut self) {}
            reify_ir::forward_kernel_capabilities!(inner);
        }
        "#,
    );
    assert_eq!(
        scan.delegators,
        vec![("W".to_string(), "inner".to_string())]
    );
    assert_eq!(scan.findings, vec![]);
}

#[test]
fn seeded_delegator_resetting_a_helper_beside_its_delegate_passes() {
    let scan = delegation_findings(
        r#"impl GeometryKernel for W {
            fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                self.inner.execute(op)
            }
            fn reset(&mut self) {
                self.counts.reset();
                self.inner.reset()
            }
            reify_ir::forward_kernel_capabilities!(inner);
        }
        "#,
    );
    assert_eq!(
        scan.delegators,
        vec![("W".to_string(), "inner".to_string())]
    );
    assert_eq!(scan.findings, vec![]);
}

#[test]
fn seeded_non_delegating_kernel_resetting_a_helper_is_not_a_delegator() {
    let scan = delegation_findings(
        r#"impl GeometryKernel for Stub {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                Err(GeometryError::OperationFailed("stub".into()))
            }
            fn reset(&mut self) { self.cache.reset() }
            reify_ir::no_kernel_capabilities!();
        }
        "#,
    );
    assert_eq!(scan.impls_seen, 1);
    assert_eq!(scan.delegators, vec![]);
    assert_eq!(scan.findings, vec![]);
}

#[test]
fn seeded_forward_macro_naming_the_delegate_passes() {
    let scan = delegation_findings(&wrapper(
        "inner",
        "reify_ir::forward_kernel_capabilities!(inner);",
    ));
    assert_eq!(
        scan.delegators,
        vec![("W".to_string(), "inner".to_string())]
    );
    assert_eq!(scan.findings, vec![]);
}

#[test]
fn seeded_non_delegating_kernel_may_serve_no_capability() {
    let scan = delegation_findings(
        r#"impl GeometryKernel for Stub {
            fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
                Err(GeometryError::OperationFailed("stub".into()))
            }
            fn reset(&mut self) {}
            fn brep_probe(&self) -> Option<&dyn BRepProbe> { None }
            reify_ir::no_kernel_capabilities!(topology_extraction, multi_body);
        }
        "#,
    );
    assert_eq!(scan.impls_seen, 1);
    assert_eq!(scan.delegators, vec![]);
    assert_eq!(scan.findings, vec![]);
}

// ---------------------------------------------------------------------------
// The workspace and the trait

#[test]
fn every_delegating_kernel_in_the_workspace_forwards_every_capability() {
    let accessors = trait_accessor_names(&kernel_trait_source());
    let mut findings = Vec::new();
    let mut delegators = BTreeSet::new();
    let (mut masked, mut impls_seen) = (0, 0);
    for path in workspace_rust_files() {
        let src = read_source(&path);
        if !src.contains(KERNEL_TRAIT) {
            continue;
        }
        let scan = delegation_findings_with(&src, &accessors)
            .unwrap_or_else(|e| panic!("{} must parse as Rust: {e}", path.display()));
        let relative = path
            .strip_prefix(workspace_root())
            .unwrap_or(&path)
            .display()
            .to_string();
        findings.extend(scan.findings.into_iter().map(|f| (relative.clone(), f)));
        delegators.extend(scan.delegators);
        masked += scan.masked;
        impls_seen += scan.impls_seen;
    }
    assert!(
        findings.is_empty(),
        "INV-GEO-5: a GeometryKernel impl whose core methods call through to a field must \
         serve every capability accessor from that field, by \
         `reify_ir::forward_kernel_capabilities!(<field>);` or a single-call hand forward. \
         To mask one accessor, put a `/// INV-GEO-5 masked: <reason>` doc line on it (a plain \
         `//` comment is invisible to this lint) and raise MASKED_ACCESSOR_CEILING.\n\
         {} finding(s):\n{findings:#?}",
        findings.len(),
    );
    assert_eq!(
        masked, MASKED_ACCESSOR_CEILING,
        "masked delegating-kernel accessors must equal MASKED_ACCESSOR_CEILING",
    );
    assert!(
        impls_seen >= 60,
        "the walk found only {impls_seen} `impl GeometryKernel for` blocks; it has stopped \
         descending into a position impls sit at",
    );
    for expected in [
        ("SingleKernelHolder", "kernel"),
        ("ObservingKernel", "inner"),
    ] {
        assert!(
            delegators.contains(&(expected.0.to_string(), expected.1.to_string())),
            "{expected:?} must be classified as delegating; delegators found: {delegators:?}",
        );
    }
}

#[test]
fn geometry_kernel_requires_its_core_and_accessors_and_lists_its_flat_defaults() {
    let src = kernel_trait_source();
    let findings = trait_shape_findings(&src, &FLAT_CAPABILITY_METHODS);
    assert!(
        findings.is_empty(),
        "{KERNEL_TRAIT_PATH}: trait GeometryKernel must give no default body to a core method \
         or capability accessor, and its defaulted flat methods must be exactly \
         FLAT_CAPABILITY_METHODS:\n{findings:#?}",
    );
    assert_eq!(
        trait_accessor_names(&src).len(),
        KernelCapability::iter().count(),
        "every KernelCapability has exactly one accessor on the trait",
    );
}
