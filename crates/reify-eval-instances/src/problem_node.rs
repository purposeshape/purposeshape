#[cfg(test)]
mod tests {
    use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, PathKey, PathName};
    use reify_eval_source::{DefinitionList, MemberKind, Sense};

    use super::problem_of;
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::problem::{ChildInstances, GuardAt, Problem, ProblemUnknown, UnknownAt};
    use crate::step_map;
    use crate::test_support::{compiled, in_entry, member_of, member_step, written_by};
    use crate::unit_key;

    /// Scenario S1's model, with declarers that give `gap` unguarded and
    /// `auto`, and a guarded constraint.
    const SOURCE: &str = "structure def Vent { param w : Length   constraint w >= 2mm }\n\
         structure def Beam { param len : Length   param k : Length = auto   constraint len + k \
         == 50mm }\n\
         structure def Asm {\n    param thick : Bool = true   param n : Int = 2   param span : \
         Length = 40mm\n    param note : Length = 1mm   param gap : Length = auto\n    let base \
         : Length = auto\n    sub b : Beam where thick { len = auto }\n    sub vents : \
         List<Vent>\n    constraint vents.count == n\n    constraint base >= span\n    \
         constraint gap >= 1mm\n    minimize base\n    constraint base <= 100mm where thick\n}\n\
         structure def Top {\n    param s : Length = 30mm\n    sub asm : Asm { span = self.s   \
         note = self.s   gap = 3mm where self.s > 10mm   constraint base <= self.s * 2 }\n}\n\
         structure def Given { sub asm : Asm { gap = 3mm } }\n\
         structure def GivenAuto { sub asm : Asm { gap = auto } }\n";

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    /// The problem of the instance of `definition` that the sub `sub` of
    /// `declarer` declares; of a root of `definition` with no declarer.
    fn problem(
        definitions: &DefinitionList,
        definition: &str,
        declarer: Option<(&str, &str)>,
    ) -> Result<Problem, InstanceFailure> {
        let table = &definitions
            .get(&in_entry(definition))
            .unwrap_or_else(|| panic!("the source defines {definition}"))
            .members;
        let (arguments, braces) = match declarer {
            Some((declarer, sub)) => {
                let (arguments, braces) = written_by(definitions, declarer, sub);
                (Some(arguments), braces)
            }
            None => (None, None),
        };
        problem_of(
            &in_entry(definition),
            table,
            arguments.as_ref(),
            braces.as_ref(),
        )
    }

    fn of_asm(declarer: &str) -> Problem {
        problem(&compiled(SOURCE), "Asm", Some((declarer, "asm")))
            .unwrap_or_else(|failure| panic!("Asm's problem is built: {failure:?}"))
    }

    fn unknown_at<'p>(problem: &'p Problem, at: &UnknownAt) -> Option<&'p ProblemUnknown> {
        problem.unknowns.iter().find(|unknown| unknown.at == *at)
    }

    fn argument_site(member: &str, key: Option<&str>, parameter: &str) -> UnknownAt {
        let anchor = AutoAnchor::Member {
            name: name(member),
            key: key.map(PathKey::new),
        };
        UnknownAt::Argument(
            AutoSite::new(anchor, vec![AutoSiteSegment::Argument(name(parameter))])
                .expect("one segment"),
        )
    }

    #[test]
    fn the_unknowns_are_listed_with_the_guards_they_are_present_under() {
        let problem = of_asm("Top");
        let base = unknown_at(&problem, &UnknownAt::Member(member_step("base")))
            .expect("the named unknown `base` is listed");
        assert!(base.guards.is_empty());
        assert_eq!(base.given_under, None);
        let len = unknown_at(&problem, &argument_site("b", None, "len"))
            .expect("the braces argument `len = auto` of `b` is listed by its auto site");
        assert_eq!(len.guards, [GuardAt::own(step_map::guard(0))]);
        assert!(
            unknown_at(&problem, &UnknownAt::Member(member_step("k"))).is_none(),
            "Beam's `k` is the unknown of `b`'s own problem"
        );
        assert_eq!(problem.unknowns.len(), 3, "{:?}", problem.unknowns);
    }

    #[test]
    fn a_keyed_entrys_auto_argument_is_listed_with_its_key() {
        let definitions = compiled(
            "structure def Vent { param w : Length = 1mm }\n\
             structure def Manifold {\n    param big : Bool = true\n    sub vents : Keyed<Vent> \
             where big {\n        \"a\" => { w = auto }\n    }\n}\n",
        );
        let problem = problem(&definitions, "Manifold", None).expect("Manifold's problem");
        let w = unknown_at(&problem, &argument_site("vents", Some("a"), "w"))
            .expect("the entry's `w = auto` is listed with its key");
        assert_eq!(w.guards, [GuardAt::own(step_map::guard(0))]);
    }

    #[test]
    fn an_auto_parameter_is_listed_unless_its_declarer_gives_it_unguarded_or_auto() {
        let gap = UnknownAt::Member(member_step("gap"));
        let guarded = of_asm("Top");
        let given = unknown_at(&guarded, &gap).expect("`gap`, given under a guard, is listed");
        assert_eq!(
            given.given_under,
            Some(GuardAt::own(step_map::braces_guard(0)))
        );
        assert!(unknown_at(&of_asm("Given"), &gap).is_none());
        assert!(
            unknown_at(&of_asm("GivenAuto"), &gap).is_none(),
            "the `auto` the declarer writes is the writer's unknown"
        );
        let root = problem(&compiled(SOURCE), "Asm", None).expect("a root's problem");
        let own = unknown_at(&root, &gap).expect("a root's `gap` is its own unknown");
        assert_eq!(own.given_under, None);
    }

    #[test]
    fn the_constraints_are_numbered_as_the_instance_numbers_them_with_their_guards() {
        let problem = of_asm("Top");
        let at: Vec<_> = problem
            .constraints
            .iter()
            .map(|constraint| constraint.at.clone())
            .collect();
        assert_eq!(
            at,
            [
                step_map::constraint(0),
                step_map::constraint(1),
                step_map::constraint(2),
                step_map::braces_constraint(0),
            ]
        );
        assert_eq!(
            problem.constraints[2].guards,
            [GuardAt::own(step_map::guard(1))]
        );
        assert!(
            !at.contains(&step_map::arguments()),
            "the verdict on arguments never bears"
        );
    }

    #[test]
    fn an_objective_is_listed_with_its_sense_and_unit() {
        let definitions = compiled(SOURCE);
        let problem = problem(&definitions, "Asm", Some(("Top", "asm"))).expect("Asm's problem");
        let objective = definitions
            .get(&in_entry("Asm"))
            .expect("Asm")
            .members
            .iter()
            .find(|member| member.kind == MemberKind::Objective)
            .and_then(|member| member.unit)
            .expect("Asm's objective has a unit");
        assert_eq!(problem.objectives.len(), 1);
        assert_eq!(problem.objectives[0].sense, Sense::Minimize);
        assert_eq!(
            problem.objectives[0].unit,
            unit_key::of(&in_entry("Asm"), objective)
        );
        assert!(problem.objectives[0].guards.is_empty());
    }

    #[test]
    fn the_outside_reads_are_the_arguments_and_writer_names_a_constraint_can_read() {
        let problem = of_asm("Top");
        assert_eq!(problem.outside.arguments, [name("span"), name("gap")]);
        assert_eq!(problem.outside.writer, [name("s")]);
    }

    #[test]
    fn the_children_are_listed_as_data() {
        let definitions = compiled(SOURCE);
        let problem = problem(&definitions, "Asm", Some(("Top", "asm"))).expect("Asm's problem");
        let names: Vec<&str> = problem
            .children
            .iter()
            .map(|child| child.member.as_str())
            .collect();
        assert_eq!(names, ["b", "vents"]);
        let b = &problem.children[0];
        assert_eq!(b.definition, in_entry("Beam"));
        assert_eq!(b.guards, [GuardAt::own(step_map::guard(0))]);
        let ChildInstances::One { arguments, braces } = &b.instances else {
            panic!("`b` is one instance: {:?}", b.instances);
        };
        assert_eq!(arguments, &member_of(&definitions, "Asm", "b").arguments);
        assert!(arguments[0].unknown);
        assert!(braces.is_some());
        let vents = &problem.children[1];
        assert_eq!(vents.definition, in_entry("Vent"));
        assert!(vents.guards.is_empty());
        assert_eq!(
            vents.instances,
            ChildInstances::Counted {
                count: step_map::count(&name("vents"))
            }
        );
    }

    #[test]
    fn an_unknown_the_problem_cannot_list_refuses_it() {
        let definitions = compiled(
            "structure def Plate { param t : Length }\n\
             structure def Made { let d = Plate(t: auto) }\n",
        );
        assert_eq!(
            problem(&definitions, "Made", None).err(),
            Some(InstanceFailure::NotBuilt(Unbuilt::Unknown))
        );
    }

    #[test]
    fn what_an_alternative_holds_refuses_the_problem() {
        let definitions = compiled(
            "structure def Alt {\n    param c : Bool = true\n    where c { let a : Length = 1mm \
             } else { let u : Length = auto }\n}\n\
             structure def Checked {\n    param c : Bool = true\n    where c { let a : Length = \
             1mm } else { constraint 2mm >= 1mm }\n}\n",
        );
        for (definition, member) in [("Alt", MemberKind::Cell), ("Checked", MemberKind::Constraint)]
        {
            assert_eq!(
                problem(&definitions, definition, None).err(),
                Some(InstanceFailure::NoKindSupplied {
                    member,
                    under_guard: true
                }),
                "{definition}"
            );
        }
    }
}
