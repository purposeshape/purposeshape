//! How an argument written by path is carried down (docs/prds/solve-on-the-core.md
//! leaf ψ₃, #12085; specification 2.8). An argument a declarer writes in a
//! sub's braces by a path through subs (`leaf.t = 5mm` written on `m`) is
//! no argument of the instance its braces are written on: `m` hands it to
//! its sub `leaf`, the path's first hop stripped, as one line of handed
//! arguments, and each instance on the way hands it on until the path is
//! spent at the instance whose parameter it names.
//!
//! A line ([`HandedLine`]) keeps what its writer wrote, the definition whose
//! text holds the units, its arguments with the path left below the
//! instance that holds it, and how many instances up its braces were
//! written (`up`). The instance holding a line also binds, per line, the
//! instance its braces were written on and that instance's writer
//! ([`crate::declarations::HANDED_INSTANCE`],
//! [`crate::declarations::HANDED_WRITER`]), so a unit of the line reads a
//! bare name where its braces' rule reads it and `self` at its writer (PRD
//! 5.4). Those bindings are places, never part of the line's content: two
//! instances handed equal lines are equal in content, and one handed a line
//! differs from one handed none (scenario P1).
//!
//! What a line passed on its way is part of its content for one kind of
//! argument alone: one that may be a shape keeps the placements of the subs
//! it was handed down through, by which it is re-expressed
//! ([`crate::handed_placements`], introduced by #13204). A length keeps
//! none, so instances handed equal lengths share, wherever the subs on the
//! way are placed.
//!
//! The hand-off rule ([`handed_to`]): the sub `h` of an instance `X`
//! receives, outermost first, each line `X` was itself handed whose next hop
//! is `h`, then the line of `X`'s declarer's path arguments whose next hop
//! is `h`. Each keeps only its arguments whose next hop is `h`, that hop
//! stripped, and counts one more instance up.
//!
//! An argument written `auto` by path is a claim (leaf ψ₄, introduced by
//! #12087): an unknown of its writer, at the site its braces' sub and its
//! path make (`/auto[m.leaf.t]`, [`crate::auto_sites`]). Its line keeps
//! that site, so the parameter it is handed to reads the writer's cell
//! there; the site is part of the line's content, so two claims by one
//! writer hand their leaves two lines that differ.
//!
//! A value an instance opened from a structure value was given by path
//! passes down by the same hops, but never as a line: it is a constant, with
//! no writer's text and no binding ([`crate::made_arguments::ValuesByPath`],
//! introduced by #13178).
//!
//! An instance on the way also declares a cell of each value handed on
//! through it, which its solve reads before its first trial
//! ([`crate::handed_cells`]).

use std::hash::{Hash, Hasher};

use reify_core::{AutoAnchor, AutoSite, DefinitionName, PathName};
use reify_eval_source::{Argument, PathArgument};

use crate::auto_sites::AutosAt;
use crate::content::hash_argument;
use crate::handed_placements::{WayDown, may_be_a_shape};

/// An argument a line hands down: the subs still to pass through below the
/// instance holding the line, outermost first, and the argument, its
/// `parameter` the path's last name. Where no sub is left, the argument is
/// for a parameter of the instance holding the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HandedArgument {
    pub(crate) below: Vec<PathName>,
    pub(crate) argument: Argument,
    /// For an argument written `auto`, a claim, its site at its writer;
    /// none for every other.
    pub(crate) site: Option<AutoSite>,
    /// For an argument that may be a shape, its way from the braces it is
    /// written in to the instance holding the line; none for every other.
    pub(crate) way: Option<WayDown>,
}

impl HandedArgument {
    /// The argument, its next hop stripped, where that hop is `sub`.
    fn through(&self, sub: &PathName) -> Option<HandedArgument> {
        let (next, rest) = self.below.split_first()?;
        (next == sub).then(|| HandedArgument {
            below: rest.to_vec(),
            argument: self.argument.clone(),
            site: self.site.clone(),
            way: self.way.as_ref().map(|way| way.entering(sub)),
        })
    }

    /// Whether the argument is for the parameter `parameter` below the subs
    /// `below` of the instance holding its line: of that instance itself
    /// where `below` is empty.
    pub(crate) fn is_for(&self, below: &[PathName], parameter: &PathName) -> bool {
        self.below == below && self.argument.parameter == *parameter
    }
}

/// One line of arguments handed down by path: written by `writer`, in the
/// braces of the instance `up` instances above the one holding the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HandedLine {
    writer: DefinitionName,
    arguments: Vec<HandedArgument>,
    up: u32,
}

impl HandedLine {
    /// The definition whose text wrote the line's arguments, whose units
    /// they are.
    pub(crate) fn writer(&self) -> &DefinitionName {
        &self.writer
    }

    /// The line's arguments, in written order.
    pub(crate) fn arguments(&self) -> &[HandedArgument] {
        &self.arguments
    }

    /// How many instances above the one holding the line its braces were
    /// written on: one for its declarer's braces.
    pub(crate) fn up(&self) -> u32 {
        self.up
    }

    /// The line, received by a sub written with `at`.
    pub(crate) fn received_by_a_placed_sub(mut self) -> Self {
        for argument in &mut self.arguments {
            argument.way = argument.way.take().map(WayDown::sub_is_placed);
        }
        self
    }

    /// The line the sub `sub` receives of this one: its arguments whose
    /// next hop is `sub`, that hop stripped, one instance further down;
    /// none where no argument passes through `sub`.
    fn through(&self, sub: &PathName) -> Option<HandedLine> {
        let arguments: Vec<HandedArgument> = self
            .arguments
            .iter()
            .filter_map(|argument| argument.through(sub))
            .collect();
        (!arguments.is_empty()).then(|| HandedLine {
            writer: self.writer.clone(),
            arguments,
            up: self.up + 1,
        })
    }
}

impl Hash for HandedLine {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.writer.hash(state);
        state.write_usize(self.arguments.len());
        for HandedArgument {
            below,
            argument,
            site,
            way,
        } in &self.arguments
        {
            below.hash(state);
            hash_argument(argument, state);
            site.hash(state);
            way.hash(state);
        }
        self.up.hash(state);
    }
}

/// Where the two bindings of a line a sub receives come from, on the
/// instance that declares the sub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LineFrom {
    /// The declaring instance's own braces, written by its declarer: the
    /// declaring instance itself and its writer.
    DeclarersBraces,
    /// The line at this index the declaring instance was itself handed: its
    /// two bindings passed on.
    DeclarersLine(usize),
}

/// The lines the sub `sub` of an instance receives, outermost first, each
/// with where its bindings come from: of `handed`, the lines that instance
/// was handed, each one whose next hop is `sub`; then, of `paths`, the
/// arguments its declarer, `writer`, wrote by path in its braces, those
/// whose first hop is `sub`, as one line, each written `auto` sited at
/// `anchor`, what those braces are written for, and each that may be a shape
/// with its way begun at `placed`, the name of the sub those braces are
/// written on where it is written with `at`.
pub(crate) fn handed_to(
    sub: &PathName,
    handed: &[HandedLine],
    writer: &DefinitionName,
    anchor: Option<&AutoAnchor>,
    placed: Option<&PathName>,
    paths: &[PathArgument],
) -> Vec<(HandedLine, LineFrom)> {
    let passed_on = handed
        .iter()
        .enumerate()
        .filter_map(|(j, line)| Some((line.through(sub)?, LineFrom::DeclarersLine(j))));
    let braces = HandedLine {
        writer: writer.clone(),
        arguments: paths
            .iter()
            .map(|path| HandedArgument {
                below: path.through.clone(),
                argument: path.argument.clone(),
                site: anchor.filter(|_| path.argument.unknown).and_then(|anchor| {
                    AutosAt::of_path(anchor, &path.through, &path.argument.parameter)
                        .whole_argument()
                }),
                way: may_be_a_shape(&path.argument).then(|| WayDown::from_braces_of(placed)),
            })
            .collect(),
        up: 0,
    }
    .through(sub)
    .map(|line| (line, LineFrom::DeclarersBraces));
    passed_on.chain(braces).collect()
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;
    use reify_eval_source::PathArgument;

    use super::{HandedLine, LineFrom, handed_to};
    use crate::content::content_of;
    use crate::handed_placements::WayDown;
    use crate::test_support::{compiled, in_entry, member_of};

    const SOURCE: &str = "structure def LeafW { param w : Length = 3mm  param v : Length = \
                          1mm }\nstructure def Mid { sub leaf : LeafW  sub other : LeafW }\n\
                          structure def Holder { sub m : Mid }\nstructure def Given { sub h : \
                          Holder { m.leaf.w = 4mm   m.other.v = 2mm   m.leaf.v = 5mm } }\n";

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    fn paths() -> Vec<PathArgument> {
        member_of(&compiled(SOURCE), "Given", "h")
            .path_arguments
            .clone()
    }

    #[test]
    fn a_sub_receives_the_arguments_whose_next_hop_it_is_one_instance_down() {
        let paths = paths();
        assert_eq!(paths.len(), 3, "{paths:#?}");
        let to_m = handed_to(&name("m"), &[], &in_entry("Given"), None, None, &paths);
        let [(line, LineFrom::DeclarersBraces)] = to_m.as_slice() else {
            panic!("`m` receives one line from its declarer's braces: {to_m:#?}");
        };
        assert_eq!(line.up(), 1);
        assert_eq!(line.writer(), &in_entry("Given"));
        assert_eq!(line.arguments().len(), 3);
        assert!(handed_to(&name("other"), &[], &in_entry("Given"), None, None, &paths).is_empty());

        let handed: Vec<_> = to_m.into_iter().map(|(line, _)| line).collect();
        let to_leaf = handed_to(&name("leaf"), &handed, &in_entry("Holder"), None, None, &[]);
        let [(line, LineFrom::DeclarersLine(0))] = to_leaf.as_slice() else {
            panic!("`leaf` receives `m`'s line passed on: {to_leaf:#?}");
        };
        assert_eq!(line.up(), 2);
        let parameters: Vec<&str> = line
            .arguments()
            .iter()
            .map(|argument| {
                assert!(argument.below.is_empty());
                argument.argument.parameter.as_str()
            })
            .collect();
        assert_eq!(parameters, ["w", "v"], "written order, `other`'s left out");
        assert!(line.arguments()[0].is_for(&[], &name("w")));
    }

    #[test]
    fn lines_handed_from_further_out_come_first() {
        let paths = paths();
        let handed: Vec<_> = handed_to(&name("m"), &[], &in_entry("Given"), None, None, &paths)
            .into_iter()
            .map(|(line, _)| line)
            .collect();
        let own = paths
            .iter()
            .map(|path| PathArgument {
                through: path.through[1..].to_vec(),
                argument: path.argument.clone(),
            })
            .collect::<Vec<_>>();
        let lines = handed_to(
            &name("leaf"),
            &handed,
            &in_entry("Holder"),
            None,
            None,
            &own,
        );
        let from: Vec<LineFrom> = lines.iter().map(|(_, from)| *from).collect();
        assert_eq!(
            from,
            [LineFrom::DeclarersLine(0), LineFrom::DeclarersBraces],
            "the line handed from further out first, then the declarer's braces"
        );
        assert_eq!(lines[0].0.up(), 2);
        assert_eq!(lines[1].0.up(), 1);
    }

    /// `GivenB` writes for its leaf a shape and a length, and through a sub
    /// of a generic definition a shape, whose argument has no declared type.
    const SHAPES: &str = "structure def LeafB { param b : Solid = box(1mm, 1mm, 1mm)  param w : \
                          Length = 3mm }\n\
                          structure def MidB { sub leaf : LeafB }\n\
                          trait Tr {}\n\
                          structure def Foo : Tr {}\n\
                          structure def Gen<T: Tr> { param k : Length = 1mm  sub leaf : LeafB }\n\
                          structure def Outer { sub g : Gen<Foo> }\n\
                          structure def GivenB { sub m : MidB { leaf.b = box(5mm, 5mm, 5mm) }  \
                          sub w : MidB { leaf.w = 4mm }  sub o : Outer { g.leaf.b = box(5mm, 5mm, \
                          5mm) } }\n";

    /// The line `GivenB` writes by path in the braces of its sub `sub`,
    /// written with `at` where `placed`, as the first sub on the path
    /// receives it.
    fn line_from(sub: &str, placed: bool) -> HandedLine {
        let paths = member_of(&compiled(SHAPES), "GivenB", sub)
            .path_arguments
            .clone();
        let (sub, writer) = (name(sub), in_entry("GivenB"));
        let placed = placed.then_some(&sub);
        let received = handed_to(&paths[0].through[0], &[], &writer, None, placed, &paths);
        let [(line, _)] = received.as_slice() else {
            panic!("one line is received: {received:#?}");
        };
        line.clone()
    }

    #[test]
    fn an_argument_that_may_be_a_shape_keeps_its_way_and_a_length_keeps_none() {
        let from = name("m");
        let way = WayDown::from_braces_of(Some(&from)).entering(&name("leaf"));
        assert_eq!(line_from("m", true).arguments()[0].way, Some(way.clone()));
        assert_eq!(
            line_from("m", true).received_by_a_placed_sub().arguments()[0].way,
            Some(way.sub_is_placed())
        );

        let through_g = line_from("o", false);
        let argument = &through_g.arguments()[0];
        assert_eq!(argument.argument.parameter_type, None);
        let line = through_g.through(&name("leaf")).expect("the path goes on");
        assert_eq!(
            line.arguments()[0].way,
            Some(
                WayDown::from_braces_of(None)
                    .entering(&name("g"))
                    .entering(&name("leaf"))
            ),
            "one of no known type may be a shape"
        );

        let length = line_from("w", true).received_by_a_placed_sub();
        assert_eq!(length.arguments()[0].way, None);
    }

    /// So instances given equal lengths by path share, whatever is placed on
    /// the way (scenario P1), and ones given a shape share only where it is
    /// re-expressed alike.
    #[test]
    fn a_placement_on_the_way_is_part_of_the_content_of_a_shape_s_line_alone() {
        let content = |sub: &str, sub_placed: bool, leaf_placed: bool| {
            let line = line_from(sub, sub_placed);
            content_of(&if leaf_placed {
                line.received_by_a_placed_sub()
            } else {
                line
            })
        };
        let every = [(false, false), (true, false), (false, true), (true, true)];
        let lengths = every.map(|(sub, leaf)| content("w", sub, leaf));
        assert_eq!(lengths, [lengths[0]; 4]);
        let shapes = every.map(|(sub, leaf)| content("m", sub, leaf));
        for (i, one) in shapes.iter().enumerate() {
            assert!(!shapes[..i].contains(one), "{:?}", every[i]);
        }
    }
}
