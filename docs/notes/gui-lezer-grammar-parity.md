# GUI Lezer grammar: parity with tree-sitter-reify

`gui/src/editor/reify.grammar` is the editor's Lezer port of
`tree-sitter-reify/grammar.js`, which is the authoritative grammar. This note
holds the parity rationale the grammar's comments point at. For each rule it
says why the rule mirrors upstream or departs from it, why a word is a
contextual (`ekw<>`) or a context-free (`kw<>`) keyword, and where the port is
knowingly more permissive than the compiler.

Sections are keyed by Lezer rule name. A grammar comment of the form
`// Parity: docs/notes/gui-lezer-grammar-parity.md § <Rule>` names one of
them.

Every cite here is a symbol: a tree-sitter rule name (`_declaration`,
`commonMembers()`), a Rust fn name (`ts_parser.rs::lower_match_arm`), or a
corpus form quoted with its file. Never a line number. The INV-DOC-1 row of
`docs/invariants.md` records that this note and the grammar keep that rule by
convention, since PLINECITE scans neither.

## Standing stances

### Direction of error

An over-permissive highlighting parser degrades to "no squiggle on a program
the compiler will still reject". An under-permissive one paints red on valid
code. So the port errs toward accepting, and leaves the rejection of members
forbidden in a position to the validator, as upstream does
(TraitDeclaration, SpecializationBody, FunctionDefinition).

The exception is a position upstream restricts *because the compiler rejects
it there*. Accepting it would invent a third dialect: the editor's reading
would diverge from both tree-sitter and the compiler exactly where
over-permissiveness misleads. Those rules stay narrow (PortBody,
MatchArmSubDecl, AutoTypeArg, NamespacedName). The mirror image holds too:
where upstream is wide and diagnoses in lowering, the port stays wide so the
editor is never stricter than the compiler (InstanceQualifiedAccess,
NamespacedCall, KeyedMemberBlock).

### kw versus ekw

`kw<term>` is `@specialize`. It replaces the `Identifier` token
unconditionally and context-free, so the word stops being an identifier
everywhere. `ekw<term>` is `@extend`. Both readings stay alive and the parse
state chooses.

Tree-sitter's lexer is parse-state-driven, so an upstream string keyword such
as `'chain'` still lexes as `identifier` wherever the keyword cannot appear.
`ekw` is therefore the upstream-faithful reading for any word the language
also admits as an ordinary name. A word that occurs in committed `.ri` sources
as an identifier, a named-argument label or a member-access receiver must be
introduced with `ekw<>`, never `kw<>`.

`at` is the motivating case. Promoting it with `kw<"at">` for the pose clause
broke committed files that pass `at` as a named-argument label:
`StepForce(at: tip_face, …)` in `examples/modal/transient_step_response.ri`,
and `at: "tip"` in
`tests/prd-gate/fixtures/r3b_displacement_at_selector_grammar.ri`.
`NamedArgument` needs `at` to keep lexing as `Identifier`. Upstream records the
same contextual treatment for `default`, `unit`, `type` and `undef`.

`ekw` is unambiguous wherever the keyword's slot cannot also hold an
identifier. No `Member` alternative begins with a bare identifier, so the
member-start keywords (`relate`, `chain`, `meta`, `sketch`, `joint`) are safe
as contextual keywords and need no marker.

`@extend` does not help in two places. Where the keyword reading and the
identifier reading sit at the same grammar position, it falls back to
`Identifier` (see WildcardPattern). Where the keyword's own slot also admits an
`Identifier`, the tokenizer never yields the keyword (see
DerivedParamAssignment).

Styling: the corpus test's KEYWORDS guard extracts every `kw<"…">` literal from
the grammar source, and `ekw<"…">` contains that substring. A contextual
keyword must therefore also be listed in KEYWORDS in
`gui/src/editor/highlight.ts`, and cannot silently go unstyled.

### Ambiguity markers versus precedence

- A precedence marker makes greedy shift win unconditionally. It is right only
  when the losing reading is unattested (itemStart).
- A `~` ambiguity marker keeps both parses alive. It is the tool when both
  readings are committed (PoseClause's `~poseWhere`, and the `~where` markers
  on member declarations).
- Where lezer-generator reports no conflict, no marker is added. An unneeded
  marker suppresses a genuine future conflict rather than surfacing it
  (ArgumentList, AutoKeyword, RelateBlock, KeyedMemberBlock, SubDerivation).

### Error-free wrong readings

Many collisions below lose silently: the wrong reading has zero error nodes.
The corpus tests (`gui/src/__tests__/reifyGrammarCorpus.test.ts`,
`gui/src/__tests__/reifyGrammarQualifiedRef.test.ts`) therefore pin node names
and node counts, not error counts.

## Declarations

### SourceFile

`module` is admitted only as the optional head of `SourceFile`, never as a
`Declaration`. A module declaration after any other declaration is then a parse
error, which enforces the top-of-file, one-per-file rule (PRD D-5 §7.2) with
no extra code, as upstream's `source_file` does.

### Declaration

`JointDefinition` is a top-level declaration only, never a `Member`: upstream
lists `joint_definition` in `_declaration`.

### FieldDefinition

Mirrors `field_definition`. The body is fixed: exactly one `source = <arm>`.
The analytical and composed arms hold an expression (in every committed case a
lambda). The sampled and imported arms hold config entries that are not
comma-separated (`repeat($.field_config_entry)`).

### PurposeDeclaration

The body is upstream's `purpose_member`: a subset of `_member`, plus
`default_declaration` and nested structure definitions. The port reuses
`Member` and adds `DefaultDeclaration` and `StructureDefinition`, which are not
members and which the corpus uses in this position. It is over-permissive in
the same direction as TraitDeclaration.

### UnitDeclaration

Both the conversion and the offset are optional. `unit` is contextual:
committed files pass it as a named-argument label (`unit: …`).

### TypeAliasDeclaration

Shares the `type` keyword with the member-level AssociatedType. The two never
compete, because one is reachable only at `Declaration` and the other only at
`Member`.

`DimensionalTypeExpr` (`Force / Area`, `Force * Length / Time`) is written flat
rather than as a recursive rule with a precedence level. The dimensional
operators are equal-precedence and left-associative, so the flat spelling is
simpler and cannot conflict with the value-level `*` and `/`.

### DefaultDeclaration

The right-hand side is an expression, not a binding value: `auto` is
meaningless for a concrete default, and upstream says so. `default` is
contextual, as upstream. `ekw<"default">` works here because no identifier
reading is live in the slot; contrast DerivedParamAssignment.

### MetaBlock

Comma-separated, unlike field config entries. `meta` is contextual. As a hard
keyword it stopped being an identifier everywhere, including as an ordinary
member-access receiver: `let label = meta.material` in
`examples/m9_combined.ri`, `let proj_name = meta.project` in
`examples/integration_full_v01.ri`. No `Member` alternative begins with a bare
identifier, so the contextual keyword needs no marker. The corpus test counts
`MetaBlock` nodes rather than errors, because a re-opened ambiguity could reach
zero errors while doubling the node.

### Pragma and Annotation

Both are standalone items, not prefixes. An annotated declaration is an
`Annotation` followed by a `Declaration`, sequenced by `Declaration*`. At
member level `Member*` sequences the pair, since upstream's `commonMembers()`
lists `annotation` (`structure def BoltedPanel` in `examples/m11_annotations.ri`
puts each `@solver_hint(...)` before the `param` it annotates).

The `@` is the same token AdHocSelector uses, and no precedence is declared for
it. An annotation's `@` only ever appears at an item start (declaration start
or member start), and the selector's only after a complete expression, so the
two never share a parse state. The corpus test pins that
`let f = body @ faces_by_normal(zdir)` still reduces to `AdHocSelector` with
`body` as its left operand. `#` is used nowhere else.

Pragma's argument list carries `!itemStart`: see itemStart.

### EnumDeclaration

A variant is a bare name (`Point`) or a named-field payload
(`Circle { radius: Length }`). `TypeParameters` is the production the structure
and trait headers use.

### ImportDeclaration

Mirrors `import_declaration`. The `String` alternative keeps the legacy
`import "foo.ri"` form. The destructured form is dotted, `import a.b.{C, D}`,
per the `import_path` production in `docs/reify-language-spec.md` §15
"Grammar Summary".

This is a deliberate divergence: the dot is folded into the opener token
`ImportItemsOpen` (`.{`). The faithful spelling `ModulePath ("." ImportItems |
…)` is a shift/reduce conflict between `("." Identifier)+` and
`ModulePath -> Identifier`. Upstream resolves it with its `[$.import_path]`
conflicts entry, and Lezer has no such hatch, so one token moves the decision
into the lexer. The token is named rather than an inline `".{"` literal because
an anonymous literal produces no tree node, and the fold (`reifyLanguage.ts`),
the brace style (`highlight.ts`) and bracket matching all need one. The cost:
`import a . { B }`, with whitespace between the `.` and the `{`, is accepted by
tree-sitter and rejected here.

### StructureDefinition

Mirrors `structure_definition`: `pub` and `def` are both optional, and the bare
`structure Foo { }` form is used by many committed fixtures.
OccurrenceDefinition has the identical header, as upstream's
`occurrence_definition`.

### TraitDeclaration

Same header shape as StructureDefinition. The body is `Block`, not a
trait-specific node. Upstream's `trait_member` is a strict subset of `_member`
(no minimize, maximize or guarded blocks) plus `function_signature`, so reusing
`Block` accepts a few members inside a trait that the compiler rejects. That is
the direction-of-error stance, and it also keeps the single `Block` entry in
`reifyLanguage.ts`'s fold and indent props correct for trait bodies.

### AssociatedType

Admitted both in a trait body (the requirement, `type Material`) and in a
structure or occurrence body (the binding, `type Material = Steel`). Upstream
lists it in both `trait_member` and `_member`, and
`examples/trait_assoc_type_material.ri` uses both spellings.

### TypeParameters and TraitBoundList

`TraitBoundList` is shared by structure, occurrence and trait headers and by
the bounds on an individual type parameter.

### Member

The topology families (port, connect, chain, forall) and `annotation` are
`commonMembers()` entries upstream, so every body that admits a member admits
them: structure, occurrence, guarded and specialization alike.

### GuardedBlock

The `~poseWhere` marker at its head is the other half of the pair on
PoseClause; see there.

### ParamDeclaration

Opens with an optional `priv`, as upstream's `param_declaration` does
(`priv param rated_torque : Real = 5` in
`examples/module_visibility/producer.ri`). Three `Member` arms can open with
`priv` (param, sub, port). They diverge on the very next token, within LR(1)
lookahead.

### LetDeclaration

The right-hand side is `bindingValue`: upstream binds it to `_binding_value`,
the alternation `param`'s default uses, so `let gap : Length = auto(free)`
(`examples/interpolation.ri`) is a `let` with a solver-determined value. The
`pub`/`priv` and `aux` prefixes transliterate `let_declaration`. The compiler
parses all three and rejects `priv` semantically (E_PRIV_REDUNDANT), not in the
grammar.

### ConstraintDefinition

A top-level declaration naming a reusable predicate set, which structures
invoke as `constraint MinThickness(t: wall)`. It never competes with the member
`ConstraintDeclaration`: at `Declaration` the `constraint` keyword is always
followed by `def`, and `Member` is unreachable from the top level. The corpus
test pins the discrimination by node name, because the wrong reading of either
would be error-free.

The body is the grammar's first repeat that mixes items with an optional tail
and bare expressions; itemStart settles it. `ConstraintDefPredicate` is its own
node rather than an inlined `expression`, so the tree tells an editor feature
that an expression is a predicate of the definition and not, say, the
right-hand side of a neighbouring `let`.

### PortDeclaration

The direction and the body are both optional, so `port output : out FullTrait`
and `port p : Fluid` are both admitted. The type is a bare `Identifier`
upstream, not a type expression, and is kept that way.

### PortDirectionKeyword

`in` and `out` had to leave the ReservedWord list for this production (see
ReservedWord). `bidi` has no corpus occurrence.

### PortBody

Not a `Block`. Upstream admits only param, let and constraint plus the two
settings. A port body that accepted `sub`, `connect` or `port` would let the
editor's fold and indent props disagree with the compiler in a position users
actually write, so this is one of the narrow exceptions to the
direction-of-error stance.

### PortDirectionSetting

`direction` (PortDirectionSetting) and `frame` (PortFrameSetting) are
contextual. Committed sources use both as ordinary
names: `let direction = normalize(velocity)` under `examples/modal/`,
`param frame : Frame3 = Frame3(…)`, and the named-argument label
`frame: mid_f`. Inside a port body no other member begins with a bare
identifier, so the contextual reading is unambiguous where it is needed.

### ConnectStatement

Both operands are full expressions (`port_ref: $ => $._expression` upstream),
which admits `connect src -> vents["intake"].inlet`.

### ConnectOperator

`<-` and `<->` are unattested in the corpus but normative. They are why the
token ordering `@precedence { "<->", "<-", "<=", "<" }` is required; without it
neither arrow is formed and `<-` lexes as `<` then `-`.

### ConnectParamAssignment

Unlike ParamAssignment, its name is never a path, as upstream's
`connect_param_assignment`.

### ChainStatement

`repeat1` upstream, so a chain has at least two links. `chain` is contextual.
Committed files use it as an ordinary name:
`examples/tolerance-stackup-3part.ri` and `examples/tolerance-stackup-rss.ri`
(`let chain = [...]`, then `stackup_worst_case(chain)`), and
`examples/integration_corner_cases.ri` (`let chain = a < b < c < d`). Upstream
spells the keyword as a plain string in `chain_statement`.

### ForallStatement

The body must start with `connect`, `chain` or `constraint`. Upstream records
that this required leading keyword is the whole discriminator against the
quantifier expression sharing the `forall` keyword. Lezer needs no marker: a
`Member` is never a bare expression, so QuantifierExpression is unreachable in
this position.

### RelateBlock

The body is a bare-expression repeat, so relations are newline-separated with
no comma (the `relate {` block in
`examples/kinematic/relate_mounted_revolute.ri`). `relate` is contextual, as
upstream treats it, which keeps it usable as a variable name.

No marker is needed. The body holds only bare expressions, so the conflict
ConstraintDefinition hits (an item's optional tail that could equally open the
next item) cannot arise, and the expression grammar's `!postfix`/`!additive`
markers already settle continuation versus new item. This bare-expression
repeat is also what merged the `|` and `||` token groups; see LambdaExpression.

### SketchBlock

Mirrors `sketch_block`; contextual for RelateBlock's reason. The body reuses
LetDeclaration and RelationMember, as upstream reuses `let_declaration` and
`relation_member`. Upstream's reserved `on <expr>` slot is intentionally absent
(PRD constrained-2d-sketch §5 D2).

### JointDefinition

A top-level declaration (`_declaration` lists `joint_definition`).
`examples/joint_dof_self_check.ri` uses both forms: `joint revolute` (bare DOF,
block body) and `joint cylindrical` (record DOF, expression body).

`joint` and `with` are contextual, matching upstream's own note: "`joint` and
`with` continue to lex as identifiers at all other parse positions". `in` is
the existing `kw<"in">` and serves the DOF range clause.

`TypeParameters`, `FnParamList` and `RelationMember` are reused, not cloned.
Reusing `RelationMember` is upstream's instruction, so a joint body lowers
through `ts_parser.rs::lower_relation_members`, as `relate_block` does.

### JointDof and JointBody

The record form of `JointDof` mirrors `enum_variant`'s named-field payload; the
`in <range>` clause is optional. In `JointBody`, `{` selects the block arm
because no expression starts with a bare `{`, as upstream's note says, so no
marker is needed.

## Sub declarations

### SubDeclaration

Upstream's `sub_declaration` arms share the whole `priv? aux? sub Identifier`
prefix and diverge only on the `=` or `:` that follows, so they are one
production with an inner choice (subArm).

The collection arm is folded into the specialization arm. Upstream spells
`sub xs : List<T>` as its own arm carrying a bare `'List'` string, which
depends on two tree-sitter lexer rules: longest match (so `Listicle<Foo>` falls
through to the specialization arm) and string-beats-regex on equal length (so
`List<Foo>` is captured by the collection arm). Lezer's tokenizer shares
neither, so transliterating the bare string would rely on a mechanism whose
preconditions do not hold. `List<Pulley>` already matches ParameterizedType,
and the CST distinction between the two arms is consumed only by Rust-side
tests (`crates/reify-syntax/tests/harness_syntax_grammar/sub_decl_specialization_body_parser_tests.rs`),
never by GUI code.

The structure-name slot is not a `TypeExpr` in either remaining arm, so
widening `TypeExpr` with NamespacedName does not reach it. Both arms are
widened explicitly (subInstanceName, subSpecializedName; see subArm), as upstream widens
every arm's `structure_name` to `choice($.identifier, $.namespaced_name)`.

### subArm

subArm, subInstanceName, subSpecializedName and subBody are named lowercase
rules rather than inline choices. Inline, the arms' optionals
multiply against `kw<"priv">?`, `kw<"aux">?` and `PoseClause?` and trip
lezer-generator's "generating a lot of choices" advisory. Lowercase, so none
appears in the tree and the node names the corpus tests pin are unchanged.

subSpecializedName's NamespacedName alternative carries an optional
type-argument tail; the ParameterizedType alternative supplies it for the
unqualified case. Upstream's specialization arm keeps its own `type_args` slot
after the widened `structure_name`, so `sub h : pp.Pulley<T>` parses there and
`ts_parser.rs::lower_sub` builds
`SubDecl { structure_name: "pp.Pulley", type_args: [T] }`. Without the tail the
editor would be stricter than the compiler. The parity is pinned on both
surfaces: `sub_specialization_arm_accepts_namespaced_name_with_type_args` in
`tree-sitter-reify/tests/qualified_ref_grammar_tests.rs`, and the
`sub h : pp.Pulley<T>` case in `reifyGrammarQualifiedRef.test.ts`. This is not
the excluded qualified-generic type form (see NamespacedName), and the shape
mirrors upstream: `NamespacedName` and `TypeArgList` come out as siblings, not
wrapped in a `ParameterizedType`.

### SpecializationBody

Accepts both param assignments and ordinary members. Rejecting the members
forbidden in this position is the validator's job upstream, not the
grammar's, so it is not the GUI parser's either.

### ParamAssignment and AssignmentPath

`bore = auto` is unambiguous against every `Member` arm, each of which starts
with a keyword token. The name may be upstream's `assignment_path`: two or more
dotted names (`mid.leaf.w`); one name stays a bare `Identifier`.

### SubDerivation

Upstream's fourth `sub_declaration` arm, the derived sub:
`sub b = mirror of a across <plane> { … }` and
`sub b = image of a under <transform> { … }` (leaf A-alpha of
`docs/prds/v0_6/assembly-derivation-toolbox.md`).

Every new word is `ekw<>`. `mirror`, `image`, `across`, `under`, `keep` and
`of` occur as ordinary identifiers in committed `.ri` sources, and `exclude`
is contextual with them so that it stays a legal name too. The corpus test's contextual-keyword battery asserts that each still
reduces to `Identifier`, which an error count alone would not catch.

Reserved, deliberately without a production:

- `symmetry` (PRD §8 item ii). A production would start capturing its committed
  occurrences as an identifier; the corpus test's `symmetry` row is the
  evidence.
- `xs[<element>]` addressing in a disposition path (PRD §8 item iii).
  DispositionPath is a dotted identifier chain only.

`keep <path> using <plane>` is reserved v2 syntax (PRD §3.3, §11): it parses
and is stored, with no v1 meaning.

No marker is needed for either expected collision:

- The instantiation arm `"=" Identifier …` against `"=" SubDerivation`.
  Upstream separates them in the lexer (an anonymous string beats the
  identifier regex on an equal-length match), a mechanism Lezer lacks. Here
  `ekw` keeps both readings alive and the next token decides: `mirror of` can
  only be a derivation, `mirror (` only a constructor.
- `across <expression> {` against VariantConstruction (`Identifier "{" …`),
  which upstream splits with GLR. lezer-generator reports no conflict.

Had either conflicted, the instrument would have been a `~` ambiguity marker
on PoseClause's model, not a precedence level.

### DerivedBody

Upstream's `derived_body`. Not SpecializationBody, which admits the full
`Member` set: a derived body admits exactly param overrides, `keep`/`exclude`
dispositions, `let` and `constraint`. The brace is required, upholding
INV-SF-7: a derivation ends in an expression, so an optional body would leave a
dangling right edge free to absorb the following line. An empty `{ }` is legal;
the derivation alone is a complete specification.

### DerivedParamAssignment

Distinct from ParamAssignment only because of upstream's `default_reset`:
`<param> = default` resets an inherited value to the prototype's declared
default, and upstream has a node for it so lowering can tell a reset from an
override without re-reading source text.

That node cannot be reproduced in Lezer. `@extend` yields its keyword token
only where the parse state does not otherwise admit `Identifier`, and this slot
admits one (`bindingValue` reaches `expression` reaches `Identifier`). A
`DefaultReset { ekw<"default"> }` rule therefore generates cleanly and never
matches, and a parser precedence marker cannot change a choice the tokenizer
makes. `kw<"default">` would force it, but it is context-free, and `default`
is a common identifier in committed sources.

So the value slot is plain `bindingValue`, `default` reads as an `Identifier`,
and the corpus test pins the divergence. Nothing is lost: the reset/override
distinction is consumed only by the Rust lowering, which reads the tree-sitter
CST. This is the same call, for the same reason, as folding the collection arm
in SubDeclaration.

### DispositionPath

Upstream's `disposition_path`: dotted identifiers, not an expression. An
expression-valued path could absorb the next newline-separated body item at its
right edge (INV-SF-7), and it would silently accept the reserved
`xs[<element>]` addressing.

### KeyedMemberBlock

`sub vents : Keyed<Vent> { "intake" => { area = 5mm } }` (`examples/keyed_vents.ri`,
`examples/keyed_forall.ri`).

Upstream's disambiguation is transliterated, not re-derived. Both block forms
open with `{`. This one requires at least one entry (upstream's `repeat1`),
while SpecializationBody takes zero or more, so an empty `{}` is a
specialization body. When non-empty, the first token after `{` decides: a
`String` selects this block, an identifier or member keyword the other. Both
readings are corpus-attested and the corpus test pins both. No marker is
needed, and `=>` was already a token.

Scope matches upstream's note: the keyed block is accepted after any
`structure_name<…>`, not only after `Keyed<…>`. Confining it to the Keyed
collection kind is a resolution concern, and narrowing it here would make the
editor reject what the compiler accepts and then diagnoses.

### KeyedMemberEntry

The overrides slot reuses SpecializationBody verbatim, upstream's stated
contract: override blocks inside a keyed sub "parse identically to a
standalone specialization-scope body". The corpus test asserts the reuse on a
node count, since a cloned production would satisfy an error count and
silently fork the two.

### PoseClause

The trailing pose, `at auto` or `at transform3(...)`, last on every arm as
upstream. `at` is contextual (see kw versus ekw).

After the pose a following `where` is ambiguous to LR(1). It may open
SubRelateBlock (shift), or end the SubDeclaration so that `where` starts a
member-level GuardedBlock (reduce). The token after `where` separates them (`{`
versus an expression), which is two tokens of lookahead; upstream gets that
from GLR, and records the same reading: a conditionless `where {` after a pose
can only be a `sub_relate_block`.

The `~poseWhere` ambiguity marker settles it, not a precedence level, although
the conflict looks like the one itemStart resolves. Precedence would make shift
win unconditionally and turn every post-pose `where` into a SubRelateBlock, but
`where determined(origin) { … }` after a pose is committed (for example in
`examples/integration_full_v01.ri` and `examples/m10_combined.ri`). Collapsing
to one parse is free for itemStart because its losing reading is unattested;
here it would regress committed files to admit a form no committed file uses.
`~` keeps both parses alive, with the `~where` markers as precedent. Both
readings are pinned by node-name assertions.

### SubRelateBlock

Upstream's `sub_relate_block`, the sub-local sibling of `relate`, reusing
RelationMember as upstream does. Conditionless by construction: the absent
guard expression is what distinguishes it from the GuardedBlock that shares its
keyword. No committed `.ri` uses it; it is kept for node shape.

### NamedArgument

The value slot is `bindingValue`, transliterating
`named_argument.value = $._binding_value`. That admits AutoKeyword
(`Bolt(length: auto)`, `examples/auto_binding_sites.ri`) beside
VariantConstruction, and keeps the two slots that share `_binding_value`
upstream from drifting apart. The production is shared by call-expression named
arguments and by SubDeclaration's instantiation `ArgList`, exactly upstream's
arrangement.

## Functions

### FunctionDefinition

Upstream declares two productions, `function_definition` (with a body) and
`function_signature` (bodyless, trait-only), plus a GLR conflict between them:
they share their whole prefix and diverge only at the `{` or `=` that may
follow the return type. Lezer is LR, so they are merged into one production
with an optional `FnBody`, and the absence of a body is the signature form. No
GUI code consumes the node-name distinction.

The merge is permissive in one direction: a bodyless `fn` is also accepted in a
structure body, where upstream admits only the body-bearing override form. Same
direction-of-error argument as TraitDeclaration.

### FnParamList

A `self` receiver optionally followed by typed params, or typed params only.
`self` is contextual. Committed sources use it heavily in expression position
(`constraint self.b.bore == 10mm`, `[self.a.line_cost, self.b.line_cost].sum`),
which tree-sitter admits because `'self'` is a bare string used only in
`fn_param_list`. A context-free `kw<"self">` would have reserved the word
globally.

### FnBody and FnLetBinding

The block form `{ let-bindings* result }` and the expression-body sugar
`= result` (`docs/reify-language-spec.md` §18 item 10). A fn-body `let` is
terminated by `;`, unlike the member-level LetDeclaration. Upstream pins the
shape in `tree-sitter-reify/test/corpus/function.txt`
(`fn f(x: Int) -> Int { let y = x; y }`). No committed `.ri` has a
multi-statement fn body, so the authoritative grammar governs.

## Types

### TypeExpr

The five-way choice transliterated from `type_expr`. The leading tokens are
unique per alternative (`(` for FunctionType, `Name<` for ParameterizedType,
`Name::` for QualifiedType, `Name.` for NamespacedName), so no precedence is
needed.

### NamespacedName

A qualified reference through an import binding: `pp.Pulley`, from
`import parts as pp` (`docs/prds/v0_6/stdlib-namespace.md` §3.3 NS-Q1).
Transliterated from `namespaced_name`, which upstream uses for both type
position and `sub`'s structure-name slot so the two cannot drift. Putting it on
`TypeExpr` makes it reachable from every type position at once, `List<pp.Pulley>`
included; `reifyGrammarQualifiedRef.test.ts` pins that.

Exactly two segments, and no `("<" TypeArgList ">")?` tail. That is a parser
conflict artifact, not a scope boundary: upstream's note on `namespaced_name`
records the tail as the one formulation that leaves an unresolved LR conflict,
so upstream omits it and the port must too, or the editor would accept what
neither tree-sitter nor the compiler does. Acceptance is therefore
position-dependent: `param p : pp.Box<T>` is rejected, while
`sub h : pp.Pulley<T>` is accepted because the sub specialization arm has its
own type-argument slot after the structure name (subSpecializedName). The
corpus test pins `pp.Box<T>` still erroring, so a later widening has to be
deliberate.

### ParameterizedType

`Box<T>`, `Tensor<2, 3, Force>`. The `<` carries `!itemStart`: see itemStart.

### QualifiedType

`Beam::Material`, `Beam::(HasMaterial::Material)`. The parenthesized form is
the FORK-G trait disambiguator. The base is widened to
`Identifier | ParameterizedType` for applied-base projection
(`Coupling<Prismatic>::MotionValue`); stopping at ParameterizedType rather than
a full `TypeExpr` avoids a recursive qualified-in-base ambiguity.

### AutoTypeArg

Upstream's `auto_type_arg`: `Bearing<auto: Seal>`, `Bearing<auto(free): Seal>`.
The bound stays a bare `Identifier`. Upstream explicitly defers composite
(`auto: A + B`) and parametric (`auto: Container<T>`) bounds, so widening it
here would invent a third dialect.

### AutoKeyword

Three arms sharing the `auto` prefix. Upstream needs explicit
`prec(2)`/`prec(1)`/`prec(0)` to settle the shift-reduce at `(`. Here content
distinguishes the arms (`free` is a distinct literal and AutoParam requires an
`=`), so no marker is added.

The `!itemStart` markers are a separate matter: they settle the bare `auto` arm
against a following item that opens with `(`, which arises only inside a
ConstraintDefinition body (see itemStart). Both parenthesised arms need one; a
marker on only the first leaves the second's conflict.

The positional seed `auto(<expr>)` is a separate node, AutoSeed. AutoParam's
value is a full expression, as upstream.

## Expressions

### bindingValue

The right-hand side of every `=` that binds a value: a param default, a `let`,
a specialization-body or connect-body param assignment, a named argument.
AutoKeyword is admitted here and not in `primaryExpression` because upstream
keeps it out of `_expression` too, so each binding site that accepts it has to
admit it. VariantConstruction is admitted here and in argument position only;
see VariantConstruction.

### MatchExpression and MatchPattern

Upstream requires at least one arm, and so does the port. The discriminant is
an expression followed by `{`, one of the shapes that collide with variant
construction (see VariantConstruction). MatchPattern's three arms are separated
by one token after the leading `Identifier`: `{` opens a binding pattern, `|`
continues an or-pattern, `=>` ends a bare one.

Do not move `_` into an or-pattern slot. `WildcardPattern` is a sibling of the
whole or-production, not of one `|`-separated slot, so in `A | _` and `_ | A`
the `_` reduces to a plain `Identifier`. This mirrors upstream's
`match_pattern`, which is
`choice(variant_binding_pattern, seq(identifier, repeat(seq('|', identifier))), '_')`.
It also mirrors the lowering, which decides wildcard by whole-pattern text at
both sites that consume a `match_pattern`:

- `ts_parser.rs::lower_match_arm`, the expression form. An or-slot `_` falls to
  the branch that pushes `MatchPattern::Variant("_")`; `MatchPattern::Wildcard`
  is reachable only from the whole-text test.
- `ts_parser.rs::lower_match_arm_decl_arm`, the declaration form. The same
  whole-text test, but this site collects plain pattern strings, so `_` arrives
  downstream as the ordinary name `"_"`.

The compiler therefore rejects an or-slot `_`: `match k { A | _ => 1mm }` is a
non-exhaustive match, and the declaration form reports that `'_'` is not a
variant. Making the editor paint `_` as a catch-all there would show the wrong
thing. Changing that is a language question, since `_` is bound, not reserved,
and it needs `grammar.js`, `ts_parser.rs` and the exhaustiveness checker to move
together. `_ | A` parsing without error here while the compiler rejects it is
accepted editor leniency: a missing error node only defers the diagnostic to the
compiler, the real gate.

### WildcardPattern

`_` already lexes as an `Identifier`. It is an `@extend` for the reason every
contextual keyword is: the language admits `_` as an ordinary name
(`structure def F { let _ = 3mm }` evaluates), so a context-free `@specialize`
would reject source the compiler accepts.

`@extend` alone never yields the node. It disambiguates only when the two
readings occupy different grammar positions. Here both sit at the same
position, MatchPattern's plain-identifier arm and `WildcardPattern`, with `=>`
following either way, and `@extend` falls back to the `Identifier` reading.
`@dynamicPrecedence` is Lezer's mechanism for choosing between ambiguous
complete parses, so it breaks the tie, and only where both readings are live.

The `@extend` carries no `@name`, unlike every `ekw<>`. `@name=WildcardPattern`
would give the token the enclosing rule's name, and both are visible in the
tree, producing `MatchPattern > WildcardPattern > WildcardPattern`; a distinct
token name adds a second, differently named node instead. An anonymous token
leaves the rule the sole bearer of the name, so exactly one `WildcardPattern`
spans the `_`, and the corpus test asserts that count.

Generator constraints that force this shape: `@dynamicPrecedence` can only be
specified on nonterminals (hence the wrapping rule), and it is a rule prop only,
since a top-level `@dynamicPrecedence { … }` block is a parse error.
Restructuring MatchPattern into `matchPatternAtom ("|" matchPatternAtom)*` does
not by itself yield the node, because rule shape does not change the
token-level fallback.

### FieldBinding

The binder is an identifier, not a nested pattern, as upstream.

### MatchArmDeclBlock

Upstream's `match_arm_decl_block`: a member-position `match` whose arms
declare a sub rather than evaluate to a value. It needs no marker against
MatchExpression, which shares its keyword and its whole `match <expr> {`
prefix: no `Member` can begin with a bare expression, so the expression form is
unreachable here. The corpus test pins both directions (an expression-position
`match` still yields MatchExpression, and a member-position `match` whose arms
are expressions errors). The patterns reuse MatchPattern verbatim, so they
cannot drift from the expression form. No committed `.ri` uses this block.

### MatchArmSubDecl

Deliberately narrower than SubDeclaration: no body, no where clause, no pose.
Upstream restricts the arm because the compiler rejects bodies and where
clauses in this position (`compile_match_arm_decl_group` in
`crates/reify-compiler/src/entity.rs`), so accepting them would invent a third
dialect rather than degrade gracefully.

### VariantConstruction

The one production in the port still narrower than upstream, and only in
`primaryExpression`.

Upstream makes it an ordinary `_primary_expression` alternative and declares a
GLR conflict, `[_primary_expression, variant_construction]`: `Name { … }`
collides with every expression that reduces to a bare identifier and is
followed by `{`. Three such shapes are committed and load-bearing:

    match outline { … }               discriminant, then `{`
    where shape == Shape.Round { … }  guard condition, then `{`
    connect outlet -> inlet { … }     right port ref, then `{`

Lezer, being LR, cannot resolve these the way GLR does, and the wrong reading
is error-free: variant construction would silently swallow the body. So the
port admits it only where a value is never followed by `{`:

- `bindingValue` and a construction's own field values. Every committed use is
  `param … = Name { … }` or `let … = Name { … }`, one of them nested
  (`examples/m6_generic_enum.ri`'s `param tree`).
- `argument` and the NamedArgument value slot. Inside an argument list a
  value's follow set is `,` or `)`, so the state after `Identifier` shifts on
  `{` with no competing reduce. Both slots are widened together because
  NamedArgument is also the value slot of SubDeclaration's `ArgList`; widening
  only the positional arm would still reject
  `Foo(shape: Circle { radius: 5mm })`.

`primaryExpression` stays narrow because `{` is in its follow set. No committed
`.ri` uses the argument form; the corpus test guards it, including an
assertion that expression-position `Name { … }` still errors.

### QuantifierExpression

Upstream gives `quantifier_expression` TRAILING_BODY_PREC, below `implies`, so
the predicate extends past every keyword operator: `forall v in vs : a and b`
is `forall v in vs : (a and b)`. The port matches by listing `quantifier` below
`kwImplies` (`docs/reify-language-spec.md` §16). It is distinct from
ForallStatement by position: no `Member` can begin with a bare expression.

### LambdaExpression

Upstream gives `lambda_expression` TRAILING_BODY_PREC too; the port lists
`lambda` below `kwImplies` (spec §16).

The `||` collision: a zero-parameter lambda opens with the same two characters
as the symbolic OR operator. No `@precedence { "||", "|" }` is declared, because
it would make `"||"` win unconditionally with no way back to `|| 1`.

`"|"` (only at an expression start, or closing a parameter list) and `"||"`
(only after a complete expression) once never shared a parse state. RelateBlock
ended that: after a complete relation the parser may both continue a binary
expression (`"||"` valid) and start a new member with a lambda (`"|"` valid).
One state admitting both merges the two tokens into one group, and a group is a
property of the token, not of the state, so maximal munch then applies
everywhere, including at `let f = ` where only `"|"` is grammatical.
lezer-generator does not report token-group merging as a conflict or a warning;
only the corpus test's snippet assertions see it.

So the zero-parameter form is its own arm, `"||" expression`. It is the same
source upstream accepts through `commaSep`'s empty case, reached by a different
token path, and it still yields one `LambdaExpression` node. It is reachable
only where an expression may start, so `a || b` is unaffected: after a complete
operand the `!or` shift beats the looser `!lambda` reduce, which also makes
`relate { a || b }` one binary relation. Node-name assertions pin all of this,
because the losing reading in each case is error-free.

### AdHocSelector

`expr @ selector(args)`, upstream `prec.left(10)`: tighter than index access
(9), looser than member access and function call (11). The port collapses 9 and
11 into the single `postfix` level, so `selector` sits immediately below it and
above every binary band.

### RangeExpression

Upstream gives ranges precedence 0, looser than every binary operator, so
`2mm + 1mm .. 10mm - 1mm` is `(2mm+1mm) .. (10mm-1mm)`. The one-sided prefix
arms share their leading token with comparison (`a < b` versus `<b`). Position
separates them, since the prefix arm has no left operand and is reachable only
where an expression may start, so `constraint thickness < 50mm` still reduces
through `CompareOp`. The corpus test pins both readings.

### BinaryExpression

The keyword logical band is spec §16 levels 13 to 15. Tree-sitter spells them
-13/-14/-15 only because its numeric scale is inverted; the order is preserved:
`implies` looser than `or`, looser than `and`, all three looser than the
symbolic `||`/`&&` band.

`%` shares the multiplicative band: upstream gives `*`, `/` and `%` an identical
`prec.left(6)`. It reuses `ArithOp` rather than a new node, so the corpus
test's OPERATOR_NODES list (which `leftOperandOf` depends on) is unchanged. `%`
is used nowhere else, so it needs no token-ordering entry
(`raw_index % count` in `examples/modulo_index_wrap.ri`).

The value-level `^` is only ever reached with whitespace around it
(`(5mm ^ 2) / (1mm ^ 2)`, `examples/unit_expressions.ri`). The contiguous form
is a unit exponent, lexed inside QuantityLiteral.

### UnaryExpression

`not` is spec §16 level 12, looser than every symbolic operator, so `not a < b`
is `not (a < b)`. That is the opposite of the symbolic `!`, which sits at the
tight `unary` level.

### primaryExpression

The expression-position `::` family (QualifiedAccess, InstanceQualifiedAccess,
TraitMethodCall) sits beside MemberAccess and FunctionCall, the postfix forms
it mirrors. NamespacedCall is the `.` twin of TraitMethodCall.

### ListLiteral, SetLiteral and MapLiteral

Transliterated from upstream's collection literals. `set` and `map` are
keyword-introduced, so both had to leave the ReservedWord list.

### String and InterpolatedString

The hole is `{expr}`, not `${expr}`: `examples/interpolation.ri`'s `let label`
is `"thickness is {t}, doubled is {2 * t}"`. `{{` and `}}` are literal content
rather than holes, which is why `StringChunk` admits a doubled brace; upstream's
`scanner.c` STRING_CONTENT block consumes a doubled brace and stops at a single
one.

`String` is a rule here and a token upstream. Tree-sitter keeps a whole-string
`token()` as a fast path and falls through to `interpolated_string` when its
brace-excluding character class fails. Lezer cannot: a whole-string token and
the bare `"` delimiter of an interpolated string overlap, so lezer-generator
forces one precedence order that applies at every quote. With the whole-string
token winning, the closing quote of an interpolated string opens a new string
running to the next quote in the file; with the delimiter winning, the
whole-string token never fires. So both readings are built from the same two
non-overlapping tokens (`stringQuote`, `StringChunk`), and the split is by rule.

Two consequences follow, and the corpus test pins both:

- The split is on the presence of a hole, not of a brace. Upstream's
  `"{{braces}}"` is an `interpolated_string` with one chunk and no holes; here
  it is a `String` with one chunk. Both agree the doubled braces are content.
- A string holding a lone unescaped brace (`"use {} for empty"`, `"a { b"`,
  `"}"`) is an error node. That is upstream-faithful: upstream narrows
  `string_literal`'s character class to exclude braces so that any unescaped
  brace falls through to `interpolated_string`, where an empty `{}` is a parse
  error. The escape is `\{` / `\}`: `StringChunk`'s `"\\" _` arm keeps
  `"a\{b\}"` clean, as upstream's `seq('\\', /./)` arm does.

Two `@skip` blocks: the string body must not skip whitespace or comments,
otherwise the spaces between chunks would be dropped from the tree and a `//`
inside a string would start a LineComment that eats the closing quote. A hole
holds a whole expression, which does need the normal skip set (`{2 * t}`).
Declaring `Interpolation` in its own block with the default skip set restores
it inside the braces only, and since `expression` is reached solely through
that block, the generator does not duplicate the expression grammar.

InterpolatedString requires at least one hole. That is what keeps it decidable
against `String` with one token of lookahead: after the leading chunk, `"`
reduces the String and `{` shifts into the first hole.

### IndexAccess

Upstream gives `index_access` `prec.left(9)`, below member access (11) and the
ad-hoc selector (10). The port's `postfix` level is the closest equivalent and
puts it beside MemberAccess and FunctionCall, which `m.rows[i]` and `f(x)[0]`
require.

### FunctionCall

The callee admits ReservedWord as well as `Identifier`: `some(u)`
(`examples/integration_corner_cases.ri`), `map_or(some(5mm), …)`
(`examples/option_map_or.ri`) and `Steel_AISI_1045(yield_stress: some(310mm))`
(`tests/prd-gate/fixtures/dcr_yield_stress_dimension_silent.ri`) each call one.

`some` and `none` appear nowhere in upstream, which parses `some(u)` as an
ordinary call on an ordinary identifier. Here they are a styling reservation
(see ReservedWord). Dropping them from the reserved list would parse these
calls too, but would drop their keyword styling; widening the callee buys the
parse and keeps the colour.

The callee stays a two-way choice rather than a general `expression`, which
would make every juxtaposed `expr (` a call candidate competing with
ParenthesizedExpression, FunctionType and AutoKeyword's parenthesised arms.
Other callee forms get their own named node (TraitMethodCall, NamespacedCall),
which also keeps them addressable for styling.

### ArgumentList

A call argument list mixes positional and named arguments freely, as upstream.
Both arms begin with `Identifier`, but the token after it decides (`:` selects
NamedArgument), so lezer-generator reports no conflict and no `~arg` marker is
added. NamedArgument is the production SubDeclaration's instantiation form
uses, keeping one node name for one concept.

### AutoSeed

Upstream's `auto_seed`, admitted only in an argument list. It is not a fourth
AutoKeyword arm, which would also admit a bare positional `auto` that upstream
rejects. No marker is needed: `auto` is a context-free `kw`, so `expression`
never starts with it. The compiler, not the grammar, rejects the seed outside
sketch scope.

The `free` arm stands in for upstream's identifier seed. Upstream reads a
positional `auto(free)` as a seed whose value is the identifier `free`, but
`free` is a context-free `kw` here and never lexes as an `Identifier`.

### QualifiedAccess

QualifiedAccess, InstanceQualifiedAccess and TraitMethodCall are the
expression-position counterparts of QualifiedType, sharing no production
with the type form. Upstream's `prec.left(9)` for the two access forms and
`prec(11)` for the call map onto the `postfix` level, as IndexAccess does.

Two separations rest on shape alone, and the corpus test asserts both:

- QualifiedAccess versus QualifiedType: both spell `::`, and only the position
  they are reached from tells them apart. A type annotation still yields
  QualifiedType, including the applied-base arm.
- InstanceQualifiedAccess versus MemberAccess: they share the whole
  `expression "."` prefix and part on the one token after the dot. `(` shifts
  into the qualified form, an identifier reduces the plain one.

InstanceQualifiedAccess (`obj.(Trait::method)`): upstream widens the
parenthesised slot to any expression and validates in lowering, with a
specific diagnostic when it is not a qualified access. The port keeps the
widening, so the editor does not reject a shape the compiler accepts and then
diagnoses.

TraitMethodCall's call tail is a separate node, as upstream's
`trait_method_call` is separate from `qualified_access`, so a bare
`Defaultable::make_default` is still a plain QualifiedAccess. The callee stays
a two-way choice for FunctionCall's reason.

### NamespacedCall

A call through an import binding: `pp.Pulley()`, `pp.compute(1, scale: 2)`
(`docs/prds/v0_6/stdlib-namespace.md` §3.3 NS-Q2 and D-7). Structurally the `.`
twin of TraitMethodCall: a whole qualified access as the callee and the shared
`ArgListExpr` as the tail, on the same `postfix` level, so `pp.Pulley` followed
by `(` shifts into the call. The token after the callee separates it from
MemberAccess, as with InstanceQualifiedAccess.

The callee is a full MemberAccess, not an inline `Identifier "." Identifier`,
mirroring `namespaced_call`, where the inline form collides with
`member_access` as a reduce-reduce ambiguity. Two consequences:

- The callee node is identical to the call-less `pp.Pulley`, which stays a plain
  MemberAccess (indistinguishable from `self.width` at parse time), so
  resolution sees one uniform base on every surface.
- A callee of three or more segments (`a.b.c()`) is syntactically accepted.
  Bare full-path qualification is out of scope (D-7, PRD §9) and the compiler
  rejects it in lowering with a specific diagnostic, so accepting it here keeps
  the editor from being stricter than the compiler.

## Keywords

### ReservedWord

`@specialize` to `ReservedWord` gives forward-compatible keyword highlighting
and makes these words a parse error as identifiers. The words remaining in the
list still parse in expression context, through `primaryExpression`.

A word promoted to a real `kw<>` production must be removed from this list:
lezer-generator permits only one replacement name per (base token, literal)
pair and otherwise fails with
`Conflicting names for specialization "def" of Identifier`. The promoted words
so far are `pub`/`def`, `module`/`as`, `set`/`map`, `not`/`and`/`or`/`implies`,
`occurrence`, `port`/`connect`/`chain`/`forall`/`exists`/`in`/`out`,
`enum`/`match` and `trait`/`fn`/`type`, plus `self` as the contextual
`ekw<"self">` (see FnParamList). Their keyword styling is pinned explicitly in
`highlight.ts`.

- `some` and `none` stay. They are forward-compatible reservations with no
  production to promote into, so removing them would only drop their styling
  and make them ordinary variable names.
- `in` and `out` are the promotions that reserve short, common English words
  globally. That is safe because no committed `.ri` uses either as an
  identifier: no `.in`/`.out` member access, no `in:`/`out:` label, no
  `let`/`param`/`sub` so named. `direction` and `frame` fail that same check,
  and are `ekw` instead (PortDirectionSetting).
- A word promoted to `kw<>` is no longer reachable from `primaryExpression`, so
  it is an error node in bare expression position (`let x = pub`), which is the
  more correct behaviour for a keyword. `set` and `map` still start a literal.
- `self` in expression position lexes as `Identifier` (variable styling)
  rather than `ReservedWord`. That matches upstream, where expression-position
  `self` is an ordinary identifier; in the receiver slot `ekw` still yields the
  styled `self` token.

## Precedence

### itemStart

The tightest level, and not an operator level at all. It resolves one shape: a
body whose repeat mixes items with an optional tail and items that are bare
expressions. The tail's opening token could also open the next item, and LR(1)
cannot tell "still finishing the previous item" from "already starting the
next".

ConstraintDefinition's body (param, let and pragma items beside a bare
ConstraintDefPredicate) is the first such repeat, with three shift/reduce
conflicts of that one shape. `!itemStart` marks the three shifts: Pragma's `(`,
ParameterizedType's `<`, and the `(` in both parenthesised AutoKeyword arms.
Without any one of them the corresponding conflict comes back.

The trade: being tightest, greedy shift always wins. That preserves `Box<T>`,
`Tensor<2, 3, Force>`, `auto(free)`, `auto(seed = 5mm)` and `#pragma(a = 1)`,
all attested in pinned files. It sacrifices the mirror image, a predicate whose
first token is `<` (the one-sided RangeExpression arm) or `(` on the line
directly after an item the parser can still extend. The five preserved readings
are pinned by node-name assertions.

The sacrificed set is wider than itemStart alone. Any item the parser can still
extend swallows a following `(` line: FunctionCall does it through `postfix`
after a bare trailing identifier (`a` then `(x) > 0` on the next line is one
predicate), and NamespacedCall does it after a trailing `.name`. No committed
`.ri` has such a pair of lines. The joined readings are pinned in
`reifyGrammarQualifiedRef.test.ts` and in
`tree-sitter-reify/test/corpus/namespaced_ref.txt`.

Precedence is the right instrument here only because the losing reading is
unattested. Where both readings are committed, an ambiguity marker is the tool:
see PoseClause.

### Operator levels

- `selector`: upstream `prec.left(10)`, between member access (11, folded into
  `postfix`) and index access (9).
- `exponent`: upstream `prec.right(8)`, tighter than unary (7) and
  multiplicative (6), so `-2 ^ 2` is `-(2 ^ 2)` and `2 * 3 ^ 2` is
  `2 * (3 ^ 2)`; the corpus test pins both. This is the spaced reading only.
- The keyword logical band (`kwNot`, `kwAnd`, `kwOr`, `kwImplies`) sits below
  the symbolic `&&`/`||` band and above `conditional`. `not` is spec §16 level
  12, looser than every symbolic operator, which is why `kwNot` is not beside
  `unary`.
- `conditional`, `quantifier` and `lambda` are loosest. Upstream gives
  `conditional_expression`, `quantifier_expression` and `lambda_expression`
  TRAILING_BODY_PREC, below `implies`, so each body extends past every keyword
  operator: `|x| a and b` is `|x| (a and b)` (spec §16). `quantifier` and
  `lambda` never compete (different leading tokens), so their relative order is
  arbitrary.

## Tokens

### Token precedence

Lezer token precedence overrides longest match. With `@precedence { A, B }`,
input `0xFFmm` where A matches `0xFF` and B matches all six characters yields A
plus an error node; B never gets a chance. Omitting the declaration is not an
option either: the generator fails with "Overlapping tokens … used in same
context".

That dictates the pair-wise shape. A bare RadixLiteral above QuantityLiteral
would break `0xFFmm`, which upstream accepts through `quantity_literal`'s radix
arm; below it, RadixLiteral would never fire, because QuantityLiteral already
matches `0xFF` as `0` plus unit `xFF`. So each narrow literal is declared as a
pair: the bare token, and a companion that matches the same literal with a
trailing unit and is aliased back to `QuantityLiteral`, with every companion
above every bare token. The longest reading is then also the
highest-precedence one.

### RadixLiteral

`0xFF`, `0b1010`, `0xDEAD_BEEF`. Upstream produces these from the
RADIX_LITERAL external token in `tree-sitter-reify/src/scanner.c` and aliases
them to `number_literal`; a distinct node name is more useful to an editor, and
both style as numbers.

Hex and binary only. The scanner admits `x`/`X` and `b`/`B` and nothing else,
so `0o17` is a quantity literal (`0` plus unit `o17`). `_` separators are part
of the run, but a trailing `_` is not.

### RadixQuantityLiteral

The radix arm of upstream's `quantity_literal`: `0xFFmm` is a quantity whose
value is written in hex, aliased to `QuantityLiteral` so callers see one node
name for one concept.

The unit classes are narrowed. Upstream's scanner consumes radix digits
greedily before the unit starts, so a unit can never begin with a character the
digit run would have eaten. The hex arm excludes hex digits from the unit's
first character, and both arms exclude `_`; otherwise this higher-precedence
token would read `0xDEAD_BEEF` as `0xDEAD` plus unit `_BEEF`, turning the
radix literal in `examples/radix_literals.ri` into a quantity.

### ImaginaryLiteral

`4j`, `4.1j`, `1.5e-3j`. ImaginaryQuantityLiteral keeps the `j`-unit carve-out: upstream's scanner
refuses the imaginary reading when a word character follows the `j`, so
`2joule` and `jk` stay quantity literals. Capital `J` never reaches here, since
the imaginary suffix is lowercase-only. `numberRun` is upstream's
`number_literal` shape.

### QuantityLiteral

Digits immediately followed by a contiguous unit expression: `80mm`, `3.5deg`,
`7850kg/m^3`, `0.5W/(m*K)`, `1m^-1`.

A token, not a parse rule. Upstream models `unit_expr` as a parse rule but
polices it with an external scanner (`_unit_expr_start`, `_unit_mul_op`,
`_unit_div_op`, `token.immediate('^')`) that fires only when the operator is
immediately adjacent and followed by something that can start a unit. Lezer has
no external scanner, so a structural transliteration would drop the contiguity
constraint and mis-parse whitespace-separated division as a unit. Contiguity is
a lexer property in both systems (`token.immediate` is a lexer directive), so
the token is the faithful translation.

The greediness bound: `unitAtom` must begin with `[a-zA-Z_(]`, as upstream's
scanner requires. That stops `25USD/1kg` being swallowed whole: the token ends
at `25USD` and `/ 1kg` is a binary division. `leftOperandOf` assertions pin it,
because the greedy parse would have zero error nodes.

### unitOp

`·` is U+00B7 MIDDLE DOT, admitted here and nowhere else, and that placement is
the safety argument. There is no general `·` operator in Reify. `unitOp` is
reachable only inside QuantityLiteral and its radix and imaginary companions,
whose shape demands a `unitAtom` after every `unitOp`, and `unitAtom` must begin
with `[a-zA-Z_(]`. So `5 · 3` and `5N· m` remain error nodes, the same guard
upstream's scanner spells as `is_unit_start`, reached structurally here. Both
boundary rows are pinned by tests.

The scanner tests the decoded codepoint `0xB7`, not the UTF-8 byte pair
`0xC2 0xB7`, and this rule matches the same single codepoint. The point is
round-tripping: `Display for DimensionVector`
(`crates/reify-core/src/dimension.rs`) joins base-unit parts with U+00B7, so
`reify eval` prints `7850 kg·m^-3`, which the language must read back
(`docs/prds/v0_6/angle-units-surface-convergence.md`, decision 7a).

### unitParen

The parenthesised denominator. The corpus attests exactly two shapes, both in
`examples/drivebelt_trait_bounds.ri`: `30.0W/(m*K)` and `880.0J/(kg*K)`. One
level deep and non-recursive: Lezer token rules compile to a DFA, so the
centre-embedded `"(" unitExpr ")"` upstream can express is not a regular
language and would not compile.

### Number

Widened to upstream's full `number_literal` shape (separators and exponent),
but that buys less than it seems. QuantityLiteral sits above Number and matches
`1_000_000` as `1` plus unit `_000_000` (and `1.0e6` as `1.0` plus unit `e6`),
so those still lex as quantities.

Lifting Number above QuantityLiteral is not the fix: precedence beats length,
so `80mm` would lex as `80` plus a dangling `mm`, and the attested `1_000mm`
(`examples/numeric_separators.ri`) is the same trap with a separator. The
companion-token trick used for radix and imaginary literals would survive that
only by excluding `_` from the start of its unit class, which would turn a
`5_myunit`-shaped quantity into an error node. That shape is hypothetical:
every `_`-in-number in committed sources has digits after the `_`. The trade is
priced against `1_000mm`, which is attested and pinned, so it is left as a
divergence; both the separator form and the exponent form are pinned by tests.

### stringQuote and StringChunk

The two string tokens are deliberately non-overlapping; see String. Inside a
string, doubled braces are content (upstream's STRING_CONTENT) and a single
brace stops the run and is left to Interpolation. The token ordering
`@precedence { StringChunk, "{", "}" }` makes `{{` beat the `"{"` delimiter,
while a lone `{` falls through because StringChunk cannot match there.

### Literal-token orderings

- `<->` beats `<-` beats `<=` beats `<`, as one ordering. Splitting it into a
  separate `{ "<->", "<-" }` block beside `{ "<=", "<" }` would leave the arrows
  unordered against `<=`, and `connect a <-> b` would lex as `<` `-` `>`.
- `->` over `-`, `::` over `:`, `=>` over `=`, and `..<`/`..` over `.`: without
  them the longer token is never formed, and arrow types, qualified types,
  `=>` arms and ranges become error nodes.
- `ImportItemsOpen` (`.{`) is the destructured import's opener; see
  ImportDeclaration.
- `;` terminates a fn-body `let` (FnLetBinding) and appears nowhere else in the
  language.
