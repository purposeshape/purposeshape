//! Which members of an instance are bodies (docs/prds/geometry-on-the-core.md
//! 5.5): a body is drawn and exported where it is made, so a geometry member
//! is a body of its instance when its description's root operation is made
//! there. Each instance lists its bodies at its fixed child `/bodies`.

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;

    use crate::host::{Host, HostAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    /// PRD 5.5's cases: a parameter given by argument (`given`), a
    /// parameter whose default is a geometry call (`geometry`), a parameter
    /// defaulted to another member (`b`), a sub (`s`), a `let` of a call
    /// (`a`, `r`), a read of a sub's body (`g`), a read of another member
    /// (`alias`) and a selector (`f`). `Given` writes an argument for
    /// `given`; `Both` for `given` and `geometry`.
    const SOURCE: &str = "structure def Sub { pub let body = box(1mm, 1mm, 1mm) }\n\
                          structure def Part { param given : Solid  \
                          param geometry : Solid = difference(box(4mm, 4mm, 4mm), box(1mm, 1mm, 1mm))  \
                          param b : Solid = a  sub s : Sub  let a = box(2mm, 2mm, 2mm)  \
                          let r = union(a, geometry)  let g = self.s.body  let alias = a  \
                          let f = face(a, \"root\") }\n\
                          structure def Given { sub p : Part { given = box(3mm, 3mm, 3mm) } }\n\
                          structure def Both { sub p : Part { given = box(3mm, 3mm, 3mm)  \
                          geometry = box(5mm, 5mm, 5mm) } }\n";

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// The answers at `paths` of `SOURCE` loaded with a root at each of
    /// `roots`, asked in order on a fresh host.
    fn answers(roots: &[&str], paths: &[&str]) -> Vec<HostAnswer> {
        let mut host = Host::new();
        let roots: Vec<_> = roots.iter().map(|root| in_entry(root)).collect();
        let loaded = host.load(
            &compiled(SOURCE),
            &MemberKinds::built(),
            &roots,
            &Settings::default(),
        );
        paths
            .iter()
            .map(|at| {
                host.answer(&loaded, &path(at))
                    .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
            })
            .collect()
    }

    fn bodies(names: &[&str]) -> HostAnswer {
        HostAnswer::Bodies(names.iter().map(|name| (*name).to_string()).collect())
    }

    /// Where `geometry` takes its default, a geometry call, it is a body,
    /// beside the `let`s of calls `a` and `r`, in declaration order; a
    /// parameter given by argument, one defaulted to another member, a read
    /// of a sub's body or of another member, and a selector are not.
    #[test]
    fn a_parameter_defaulted_to_a_call_and_the_lets_of_calls_are_bodies() {
        assert_eq!(
            answers(&["Given"], &["Given.p/bodies"]),
            [bodies(&["geometry", "a", "r"])]
        );
    }

    /// Where `geometry` is given an argument, it is no body of `Part`: the
    /// shape is made where its argument is written.
    #[test]
    fn a_parameter_given_an_argument_is_no_body() {
        assert_eq!(
            answers(&["Both"], &["Both.p/bodies"]),
            [bodies(&["a", "r"])]
        );
    }

    /// A sub's body is its own instance's, and an instance with no geometry
    /// member of its own lists none.
    #[test]
    fn a_sub_s_body_is_listed_by_the_sub_and_not_by_its_declarer() {
        assert_eq!(
            answers(&["Given"], &["Given.p.s/bodies", "Given/bodies"]),
            [bodies(&["body"]), bodies(&[])]
        );
    }
}
