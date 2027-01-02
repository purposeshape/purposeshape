//! The forms of each definition that the two passes of the second output
//! settle, what a table can read ([`crate::can_read`]) and what its sources
//! can affect ([`crate::can_affect`]) (docs/prds/solve-on-the-core.md
//! section 5.3, #13149). An argument a definition writes for an instance
//! below it decides nothing where a path from further out replaces it ("The
//! outermost line holds", Leo, 2026-12-15), so what a definition's
//! constraints can read, and what its sources can affect, depends on the
//! paths its instances are handed. A [`Form`] is a definition with those
//! paths, kept only where such a path replaces an argument written on the
//! way: the plain form, handed nothing, and one more for each other set
//! some instance of the program is handed. A program in which no path
//! replaces an argument has the plain forms alone.
//!
//! Which forms a definition has follows from its own body and the paths
//! written in the program, never from which definition writes its instances,
//! as which paths it is handed does ([`crate::handed_paths`]): a definition
//! copied under another name has the forms the original has (scenario C1,
//! docs/prds/instances-on-the-core.md section 10).
//!
//! What a form writes for the instances below it is read here
//! ([`Forms::written`]) and nowhere else, less the arguments that decide
//! nothing by the rule of [`crate::argument_holding`]. So no layer above
//! ever sees a replaced argument, and a relation that is a reading of the
//! closures needs no correction for one.
//!
//! What a pass records of a table is one record per form of the instance
//! the table is of ([`Forms::by_handed`]); a braces table's instance takes
//! the forms of [`Forms::taken_by`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use reify_core::{AutoAnchor, DefinitionName, PathElement, PathKey, PathName, PathStep};

use crate::argument_holding::{decides_nothing, own_by_name, own_by_path};
use crate::by_handed::ByHanded;
use crate::constructor_sites::definition_text;
use crate::definition_list::Definition;
use crate::handed_in::HandedIn;
use crate::handed_paths::{HandedPaths, written_paths};
use crate::made_reads::{MadeDefinition, made_value};
use crate::member_table::{DeclaredType, Member, MemberTable};
use crate::table_affects::HandedPath;
use crate::table_walk::{
    Holder, Written, definitions_by_name, named, reachable, walk, written_instances,
};
use crate::unit::{Argument, PathArgument};

/// A definition with the paths its instances are handed that replace an
/// argument ([`Forms::handed_in`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Form<'d> {
    pub(crate) definition: &'d Definition,
    /// Which of the definition's forms it is; 0 is the plain one.
    at: usize,
}

/// What tells a form from every other: its definition's name, which names it
/// once, and which of its forms it is. What a pass keeps per form is keyed
/// by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FormKey<'d> {
    definition: &'d DefinitionName,
    at: usize,
}

impl<'d> Form<'d> {
    pub(crate) fn key(self) -> FormKey<'d> {
        FormKey {
            definition: &self.definition.name,
            at: self.at,
        }
    }
}

impl PartialEq for Form<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Form<'_> {}

/// An instance one level below that a member writes: a single sub, a keyed
/// entry, or a typed connect's connector.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum BelowKey {
    Written(Holder),
    Connect(u64),
}

impl BelowKey {
    pub(crate) fn steps(&self) -> Vec<PathStep> {
        match self {
            BelowKey::Written(holder) => [PathStep::Member(holder.sub.clone())]
                .into_iter()
                .chain(
                    holder
                        .key
                        .iter()
                        .map(|key| PathStep::Element(PathElement::Key(key.clone()))),
                )
                .collect(),
            BelowKey::Connect(index) => vec![PathStep::Connect(*index)],
        }
    }

    /// Where the unknowns written as its arguments are named (rule F).
    pub(crate) fn anchor(&self) -> AutoAnchor {
        match self {
            BelowKey::Written(holder) => AutoAnchor::Member {
                name: holder.sub.clone(),
                key: holder.key.clone(),
            },
            BelowKey::Connect(index) => AutoAnchor::Connect(*index),
        }
    }

    /// The member of its writer that a read of it passes through: its sub,
    /// or its keyed collection. None for a connector, which no read names.
    pub(crate) fn member(&self) -> Option<&PathName> {
        match self {
            BelowKey::Written(holder) => Some(&holder.sub),
            BelowKey::Connect(_) => None,
        }
    }

    /// Whether a read naming the entry `key` reads this instance: that keyed
    /// entry, or any where `key` names none.
    pub(crate) fn read_by(&self, key: Option<&PathKey>) -> bool {
        match self {
            BelowKey::Written(holder) => key.is_none() || holder.key.as_ref() == key,
            BelowKey::Connect(_) => false,
        }
    }

    /// The key of the single sub `sub`, which a handed path passes through.
    pub(crate) fn sub(sub: &PathName) -> Self {
        BelowKey::Written(Holder {
            sub: sub.clone(),
            key: None,
        })
    }
}

/// An instance a form writes, with what it writes for it.
pub(crate) struct WrittenBelow<'d> {
    pub(crate) key: BelowKey,
    /// Its definition, with what it is handed; `None` where the pass does
    /// not know the definition.
    pub(crate) target: Option<Form<'d>>,
    /// The arguments written for it by name that can decide something.
    pub(crate) arguments: Vec<&'d Argument>,
    /// The arguments its braces write by path that can decide something;
    /// none for a connector.
    pub(crate) path_arguments: Vec<&'d PathArgument>,
    pub(crate) braces: Option<&'d MemberTable>,
}

/// The forms of the definitions a program reaches, and what looks a
/// definition up.
pub(crate) struct Forms<'d> {
    definitions: HashMap<&'d DefinitionName, &'d Definition>,
    /// Each definition by its path text, which a named function's body
    /// names a constructor's definition by.
    by_text: HashMap<String, &'d Definition>,
    /// The definitions the program reaches, the program's first.
    reached: Vec<&'d Definition>,
    /// The paths each definition is handed, and which may bring an instance.
    handed: HandedPaths<'d>,
    /// Of those, the ones that replace an argument, for each definition
    /// that has any: what tells its forms apart.
    replacing: HashMap<&'d DefinitionName, BTreeSet<HandedPath>>,
    /// What the instances of each such definition are handed, cut to those
    /// paths: one entry per form, ordered, nothing handed first.
    sets: HashMap<&'d DefinitionName, Vec<HandedIn>>,
    /// The one entry of every other definition's.
    plain: [HandedIn; 1],
    /// What each form writes for the instances below it, by the member that
    /// writes it, a member that writes nothing left out ([`Forms::written`]).
    written: HashMap<FormKey<'d>, WrittenByMember<'d>>,
}

/// What a form writes for the instances below it, by the address of the
/// member that writes it, which stays while the definitions are borrowed.
type WrittenByMember<'d> = HashMap<*const Member, Vec<WrittenBelow<'d>>>;

impl<'d> Forms<'d> {
    /// The forms of the definitions of `program` and those of `stdlib` it
    /// reaches.
    pub(crate) fn of(program: &'d [Definition], stdlib: &'d [Definition]) -> Self {
        let definitions = definitions_by_name(program, stdlib);
        let by_text = definitions
            .values()
            .map(|definition| (definition_text(&definition.name), *definition))
            .collect();
        let handed = HandedPaths::of(&definitions);
        let replacing = handed
            .by_definition
            .iter()
            .filter_map(|(name, paths)| {
                let replacing: BTreeSet<HandedPath> = paths
                    .iter()
                    .filter(|path| replaces(&definitions, definitions[name], path))
                    .cloned()
                    .collect();
                (!replacing.is_empty()).then_some((*name, replacing))
            })
            .collect();
        let mut forms = Self {
            definitions,
            by_text,
            reached: Vec::new(),
            handed,
            replacing,
            sets: HashMap::new(),
            plain: [HandedIn::default()],
            written: HashMap::new(),
        };
        forms.reached = forms.reached_from(program);
        forms.sets = forms.each_set();
        forms.written = forms
            .each()
            .into_iter()
            .map(|form| (form.key(), forms.written_by_member(form)))
            .collect();
        forms
    }

    /// The definitions `program`'s reach through their subs, collections,
    /// connectors and the instances their units make, `program`'s first,
    /// each once.
    fn reached_from(&self, program: &'d [Definition]) -> Vec<&'d Definition> {
        reachable(program, &self.definitions, |definition| {
            let mut made = Vec::new();
            for (_, unit) in definition.units.iter() {
                made.extend(
                    unit.sites
                        .iter()
                        .filter_map(|site| self.definition(&site.definition)),
                );
                if let Some(value) = made_value(unit) {
                    made.extend(self.made_definition(&value.definition));
                }
            }
            made
        })
    }

    /// [`Forms::sets`]: of the least set of `HandedIn`s that holds the empty
    /// one and, for each reached definition handed each it holds, what each
    /// instance it writes is handed, those that differ for the definition.
    /// Finite, since each is made of suffixes of the paths written.
    fn each_set(&self) -> HashMap<&'d DefinitionName, Vec<HandedIn>> {
        let mut held = BTreeSet::from([HandedIn::default()]);
        let mut pending = vec![HandedIn::default()];
        while !self.replacing.is_empty()
            && let Some(handed) = pending.pop()
        {
            for definition in &self.reached {
                let cut = self.cut(definition, &handed);
                if cut.is_empty() && !handed.is_empty() {
                    continue;
                }
                walk(&definition.members, &mut Vec::new(), &mut |member, _| {
                    for written in written_instances(member) {
                        let Some(target) = self.written_definition(written.target) else {
                            continue;
                        };
                        let below = self.cut(target, &handed_below(&cut, &written));
                        if held.insert(below.clone()) {
                            pending.push(below);
                        }
                    }
                });
            }
        }
        self.replacing
            .iter()
            .map(|(name, paths)| {
                let sets: BTreeSet<HandedIn> =
                    held.iter().map(|handed| handed.among(paths)).collect();
                (*name, sets.into_iter().collect())
            })
            .collect()
    }

    /// `handed`, cut to what replaces an argument in `definition`.
    fn cut(&self, definition: &Definition, handed: &HandedIn) -> HandedIn {
        match self.replacing.get(&definition.name) {
            Some(replacing) if !handed.is_empty() => handed.among(replacing),
            _ => HandedIn::default(),
        }
    }

    fn sets_of(&self, definition: &Definition) -> &[HandedIn] {
        self.sets
            .get(&definition.name)
            .map_or(&self.plain, Vec::as_slice)
    }

    /// Every form of every definition reached, the program's definitions
    /// first, each one's plain form before its others.
    pub(crate) fn each(&self) -> Vec<Form<'d>> {
        self.reached
            .iter()
            .flat_map(|definition| self.of_definition(definition))
            .collect()
    }

    /// The forms of `definition`, the plain one first.
    pub(crate) fn of_definition(&self, definition: &'d Definition) -> Vec<Form<'d>> {
        (0..self.sets_of(definition).len())
            .map(|at| Form { definition, at })
            .collect()
    }

    /// `definition` handed nothing that replaces an argument.
    pub(crate) fn plain(&self, definition: &'d Definition) -> Form<'d> {
        Form { definition, at: 0 }
    }

    /// `definition` handed `handed`.
    fn handed_form(&self, definition: &'d Definition, handed: &HandedIn) -> Form<'d> {
        let at = self
            .sets_of(definition)
            .binary_search(&self.cut(definition, handed))
            .expect("a definition reached has a form for what each form that writes it hands it");
        Form { definition, at }
    }

    /// The paths `form`'s instances are handed that replace an argument.
    pub(crate) fn handed_in(&self, form: Form<'d>) -> &HandedIn {
        &self.sets_of(form.definition)[form.at]
    }

    /// The paths `definition` is handed that replace an argument.
    fn replacing(&self, definition: &Definition) -> BTreeSet<HandedPath> {
        self.replacing
            .get(&definition.name)
            .cloned()
            .unwrap_or_default()
    }

    /// The paths `definition` is handed, ordered.
    pub(crate) fn handed_of(&self, definition: &Definition) -> &[HandedPath] {
        self.handed
            .by_definition
            .get(&definition.name)
            .map_or(&[], Vec::as_slice)
    }

    /// Whether a path `form`'s definition is handed may bring an instance to the
    /// one it writes at `key`: the path ends at a parameter there, and an
    /// argument written for it, further out, may make one. A keyed entry and a
    /// connector are handed none.
    pub(crate) fn brought_by_path(&self, form: Form<'d>, key: &BelowKey) -> bool {
        self.handed_of(form.definition)
            .iter()
            .filter(|path| path.below().is_none() && BelowKey::sub(path.first()) == *key)
            .any(|path| self.handed.bringing.contains(path))
    }

    /// The forms the instance `written`, which `member` of `definition`
    /// writes, takes, over the forms of `definition`; none where the pass
    /// does not know its definition. What a pass records of its braces is by
    /// the form of the instance alone: `definition`, their writer, is read
    /// there in its plain form. The affect pass loses nothing by it, since it
    /// names what braces read of their writer by the cell read, alike in each
    /// form. The can-read pass follows such a read through what the writer
    /// gives its own subs, so the names it records there are those of the
    /// plain form ([`crate::table_reads::Readable::writer`]).
    pub(crate) fn taken_by(
        &self,
        definition: &'d Definition,
        member: &'d Member,
        written: &Written<'d>,
    ) -> Vec<Form<'d>> {
        let key = BelowKey::Written(written.holder.clone());
        self.of_definition(definition)
            .into_iter()
            .flat_map(|form| self.written(form, member))
            .filter(|below| below.key == key)
            .filter_map(|below| below.target)
            .collect()
    }

    /// What `record` says of a table whose instance is of `definition` in
    /// each of the forms `taken`: of the plain form, and of each other form
    /// taken.
    pub(crate) fn by_handed<R>(
        &self,
        definition: &'d Definition,
        taken: Vec<Form<'d>>,
        record: impl Fn(Form<'d>) -> R,
    ) -> ByHanded<R> {
        let plain = self.plain(definition);
        let mut others = BTreeMap::new();
        for form in taken.into_iter().filter(|form| *form != plain) {
            others
                .entry(self.handed_in(form).clone())
                .or_insert_with(|| record(form));
        }
        ByHanded::new(record(plain), self.replacing(definition), others)
    }

    pub(crate) fn definition(&self, name: &DefinitionName) -> Option<&'d Definition> {
        self.definitions.get(name).copied()
    }

    fn made_definition(&self, made: &MadeDefinition<'_>) -> Option<&'d Definition> {
        match made {
            MadeDefinition::Bound(name) => self.definition(name),
            MadeDefinition::Named(text) => self.by_text.get(*text).copied(),
        }
    }

    /// The form of an instance a constructor call makes, which no path is
    /// handed.
    pub(crate) fn made(&self, made: &MadeDefinition<'_>) -> Option<Form<'d>> {
        self.made_definition(made)
            .map(|definition| self.plain(definition))
    }

    /// The definition `target` declares an instance of, where the program
    /// lists it.
    pub(crate) fn written_definition(&self, target: &DeclaredType) -> Option<&'d Definition> {
        match target {
            DeclaredType::Definition(name) => self.definition(name),
            _ => None,
        }
    }

    /// The instances `member`, of `form`'s table, writes one level below:
    /// each with its definition in the form it takes there, and the
    /// arguments, by name and by path, no other argument replaces. Worked out
    /// once, when the forms are built, since a pass asks it for each read of
    /// every round.
    pub(crate) fn written(&self, form: Form<'d>, member: &'d Member) -> &[WrittenBelow<'d>] {
        self.written
            .get(&form.key())
            .expect("a form a pass asks about is one of a definition reached")
            .get(&std::ptr::from_ref(member))
            .map_or(&[], Vec::as_slice)
    }

    fn written_by_member(&self, form: Form<'d>) -> WrittenByMember<'d> {
        let mut found = HashMap::new();
        walk(
            &form.definition.members,
            &mut Vec::new(),
            &mut |member, _| {
                let written = self.written_of(form, member);
                if !written.is_empty() {
                    found.insert(std::ptr::from_ref(member), written);
                }
            },
        );
        found
    }

    /// [`Forms::written`], worked out. A path `form`'s instances are handed
    /// goes on through a single sub alone, so a keyed entry is handed its own
    /// braces' paths, and a connector none.
    fn written_of(&self, form: Form<'d>, member: &'d Member) -> Vec<WrittenBelow<'d>> {
        let handed = self.handed_in(form);
        let mut found: Vec<WrittenBelow<'d>> = written_instances(member)
            .into_iter()
            .map(|written| {
                let on_the_way = |below: &[PathName], parameter: &PathName| {
                    guarded_further_out(handed, &written.holder, below, parameter)
                };
                WrittenBelow {
                    target: self
                        .written_definition(written.target)
                        .map(|target| self.handed_form(target, &handed_below(handed, &written))),
                    arguments: deciding(written.arguments, on_the_way),
                    path_arguments: deciding_by_path(written.path_arguments, on_the_way),
                    braces: written.braces,
                    key: BelowKey::Written(written.holder.clone()),
                }
            })
            .collect();
        if let Some(connection) = &member.connection
            && let Some(connector) = &connection.connector
        {
            found.push(WrittenBelow {
                key: BelowKey::Connect(connection.index),
                target: self
                    .definition(&connector.definition)
                    .map(|definition| self.plain(definition)),
                arguments: deciding(&connector.arguments, |_, _| Vec::new()),
                path_arguments: Vec::new(),
                braces: None,
            });
        }
        found
    }
}

/// Whether `path`, handed to `definition`, replaces an argument on its way:
/// one some declaration of its first hop is given, by name where the path
/// ends there and by path otherwise, or one further in. The path gets
/// shorter at each step, so this ends in a recursive definition too.
fn replaces(
    definitions: &HashMap<&DefinitionName, &Definition>,
    definition: &Definition,
    path: &HandedPath,
) -> bool {
    named(&definition.members, path.first())
        .into_iter()
        .flat_map(written_instances)
        .filter(|written| written.holder.key.is_none())
        .any(|written| match path.below() {
            None => written
                .arguments
                .iter()
                .any(|argument| argument.parameter == *path.parameter()),
            Some(below) => {
                written_paths(written.path_arguments).any(|(path, _)| path == below)
                    || match written.target {
                        DeclaredType::Definition(name) => definitions
                            .get(name)
                            .is_some_and(|target| replaces(definitions, target, &below)),
                        _ => false,
                    }
            }
        })
}

/// What the instance `written` writes is handed by a definition handed
/// `handed`.
fn handed_below(handed: &HandedIn, written: &Written<'_>) -> HandedIn {
    let own = written_paths(written.path_arguments);
    match &written.holder.key {
        None => handed.below(&written.holder.sub, own),
        Some(_) => HandedIn::of(own),
    }
}

/// Whether what `handed` holds for `parameter` below the subs `below` of
/// what is written at `holder` is guarded: one entry where the path is
/// handed, none otherwise.
fn guarded_further_out(
    handed: &HandedIn,
    holder: &Holder,
    below: &[PathName],
    parameter: &PathName,
) -> Vec<bool> {
    if handed.is_empty() || holder.key.is_some() {
        return Vec::new();
    }
    let through = [&holder.sub].into_iter().chain(below).cloned().collect();
    HandedPath::new(through, parameter.clone())
        .ok()
        .and_then(|path| handed.guarded(&path))
        .into_iter()
        .collect()
}

/// Of `arguments`, written by name for one instance, those no other
/// argument replaces; `outer` says for a target, by the subs below the
/// instance and the parameter, whether each writer of it from further out is
/// guarded.
fn deciding(
    arguments: &[Argument],
    outer: impl Fn(&[PathName], &PathName) -> Vec<bool>,
) -> Vec<&Argument> {
    arguments
        .iter()
        .filter(|argument| {
            let own = own_by_name(arguments, &argument.parameter);
            !decides_nothing(&outer(&[], &argument.parameter), &own, argument)
        })
        .collect()
}

/// [`deciding`], of the arguments `paths` written by path in one braces
/// body.
fn deciding_by_path(
    paths: &[PathArgument],
    outer: impl Fn(&[PathName], &PathName) -> Vec<bool>,
) -> Vec<&PathArgument> {
    paths
        .iter()
        .filter(|path| {
            let parameter = &path.argument.parameter;
            let own = own_by_path(paths, &path.through, parameter);
            !decides_nothing(&outer(&path.through, parameter), &own, &path.argument)
        })
        .collect()
}

#[cfg(test)]
mod tests;
