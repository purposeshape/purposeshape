//! What the source tells of the contents of an instance one level below a
//! definition's own table (docs/prds/solve-on-the-core.md 5.3, #13325): whether
//! its definition's lines and what is written for it, each listed by
//! [`AffectClosures::below_instances`](crate::affect_closures::AffectClosures::below_instances)
//! or in its braces, are all that can be inside it. [`crate::inside`] settles
//! over this what lies there at any depth.
//!
//! An instance a unit makes is listed where a member is named for it. One made
//! on the way is listed nowhere: by an argument, in the call of a constructor or
//! of a function or in a function either calls, by an argument a path hands in
//! from further out, or by a line of a sub's braces. Its constraints count all
//! the same, so what holds it may hold a constraint ([`Contents::Unseen`]). So
//! does a definition a line of which makes one otherwise than as a named
//! member's value: in a guard, a count, a placement or a port's body
//! ([`own_lines_make_unlisted`]). Each unit is asked looking into the functions
//! it calls ([`crate::instance_making`]), so a call of a function of lengths
//! hides nothing.

use crate::definition_forms::{Form, Forms, WrittenBelow};
use crate::definition_list::Definition;
use crate::member_table::{Member, MemberTable};
use crate::table_walk::{argument_units, own_units, placement_unit, walk};
use crate::unit::{Unit, Units};
use crate::unit_id::UnitId;

/// What the source tells of an instance's contents.
pub(crate) enum Contents<'d> {
    /// There is no instance: the unit that might have made one makes none.
    Nothing,
    /// What the definition's own lines, in the form taken there, and what is
    /// written for the instance say, all of it listed; of a list, what they
    /// say of each element.
    Of(Form<'d>),
    /// Something no list of the pass names may be inside: a constraint and an
    /// objective both.
    Unseen,
}

impl<'d> Contents<'d> {
    /// Of the instance `below`, which `form`, one of `forms`, writes. What a
    /// path written here or further out brings below it is in the record of the
    /// definition that writes the instance the path ends at.
    pub(crate) fn written(forms: &Forms<'d>, form: Form<'d>, below: &WrittenBelow<'d>) -> Self {
        // Whichever braces or call it is written in, its unit is `form`'s.
        let units = &form.definition.units;
        let mut arguments = below.arguments.iter();
        let brought = arguments.any(|argument| any_makes(units, argument_units(argument)))
            || forms.brought_by_path(form, &below.key)
            || below.braces.is_some_and(|table| lines_make(units, table));
        match below.target {
            Some(target) if !brought => Contents::Of(target),
            _ => Contents::Unseen,
        }
    }

    /// Of the instance of `target` the value of `unit` is, made by a call the
    /// pass sees.
    pub(crate) fn made(target: Form<'d>, unit: &Unit) -> Self {
        if unit.may_make_another_looking_into_functions() {
            Contents::Unseen
        } else {
            Contents::Of(target)
        }
    }

    /// Of what `unit`, whose value the pass does not see made, makes.
    pub(crate) fn of_unseen_value(unit: &Unit) -> Self {
        if unit.may_make_instances_looking_into_functions() {
            Contents::Unseen
        } else {
            Contents::Nothing
        }
    }

    /// Of each element of a list, whose definition is `element` where the pass
    /// knows it. An element is given nothing.
    pub(crate) fn listed(element: Option<Form<'d>>) -> Self {
        element.map_or(Contents::Unseen, Contents::Of)
    }
}

/// Whether a line of `definition`'s own table, or of a port's body in it, may
/// make an instance no entry lists. The one a named member's expression makes
/// has an entry, where the table writes it; nothing of a port's body has.
pub(crate) fn own_lines_make_unlisted(definition: &Definition) -> bool {
    let units = &definition.units;
    let mut makes = false;
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        let listed = member.name.as_ref().and(member.unit);
        makes = makes
            || line_makes(units, member, listed)
            || member
                .port
                .as_ref()
                .is_some_and(|port| lines_make(units, &port.cells));
    });
    makes
}

/// Whether a line of `table`, whose units are among `units`, may make an
/// instance: of a table whose lines have no entry, a sub's braces or a port's
/// body.
fn lines_make(units: &Units, table: &MemberTable) -> bool {
    let mut makes = false;
    walk(table, &mut Vec::new(), &mut |member, _| {
        makes = makes || line_makes(units, member, None);
    });
    makes
}

/// Whether the line `member` may make an instance by its guard, its expression
/// or the placement of its sub, `listed` left out. An objective's own
/// expression is left out too: no summary counts the constraints of an instance
/// it makes, and the objective of an instance's own body turns nothing down for
/// them.
fn line_makes(units: &Units, member: &Member, listed: Option<UnitId>) -> bool {
    let ranked = member.objective.as_ref().and(member.unit);
    let own = own_units(member).filter(|unit| Some(*unit) != listed && Some(*unit) != ranked);
    any_makes(units, own.chain(placement_unit(member)))
}

/// Whether one of `asked`, units of `units`, may make an instance.
fn any_makes(units: &Units, mut asked: impl Iterator<Item = UnitId>) -> bool {
    asked.any(|unit| units.get(unit).may_make_instances_looking_into_functions())
}
