//! The measure kind (PRD solve-on-the-core 5.6, leaf ε₁ #11838): the
//! measure of a constraint, a child of its constraint node at the fixed
//! word `measure`.

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{DimensionVector, InstancePath};
    use reify_ir::Value;

    use crate::cause::Class;
    use crate::host::{
        Host, HostAnswer, ImpliedState, Loaded, MeasureAnswer, Settings, TermAnswer, Totals,
        VerdictAnswer,
    };
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    /// A model with a measured conjunction, an enum comparison, a
    /// guarded-false constraint and a forall block over a list collection.
    const MEASURED: &str = "enum Mode { A, B }\nstructure def Vent { param w : Length = 1mm \
                            }\nstructure def M { param x : Length = 5mm  param mode : Mode = \
                            Mode.A  param n : Int = 2  sub vents : List<Vent>  constraint \
                            vents.count == n  constraint x >= 3mm and x <= 9mm  constraint mode \
                            == Mode.A  constraint x > 1mm where x > 8mm  forall v in vents : \
                            constraint v.w <= 2mm }\n";

    /// A model of two objectives, one read through a `let`.
    const TERMS: &str = "structure def T { param rail : Length = 3mm  param post : Length = \
                         4mm  let total = rail + post  minimize total  minimize 2 * post }\n";

    const MEASURE_KIND: &str = "instances.measure";

    fn path(text: &str) -> InstancePath {
        InstancePath::from_str(text).expect("a test path parses")
    }

    fn loaded(host: &mut Host, source: &str, root: &str) -> Loaded {
        host.load(
            &compiled(source),
            &MemberKinds::built(),
            &[in_entry(root)],
            &Settings::default(),
        )
    }

    /// The millimetres of a length, panicking on any other value.
    fn millimetres(value: &Value) -> f64 {
        match value {
            Value::Scalar {
                si_value,
                dimension,
            } if *dimension == DimensionVector::LENGTH => si_value * 1000.0,
            other => panic!("a length, not {other:?}"),
        }
    }

    fn assert_millimetres(found: &[Value], expected: &[f64]) {
        let found: Vec<f64> = found.iter().map(millimetres).collect();
        assert_eq!(found.len(), expected.len(), "{found:?} is {expected:?}");
        for (found, expected) in found.iter().zip(expected) {
            assert!(
                (found - expected).abs() < 1e-9,
                "{found} mm is {expected} mm"
            );
        }
    }

    /// The differences and implied state of the measure at `at`, which has
    /// one.
    fn measured(host: &mut Host, loaded: &Loaded, at: &str) -> (Vec<Value>, ImpliedState) {
        match host.measure(loaded, &path(at)) {
            Ok(MeasureAnswer::Measure {
                differences,
                implies,
            }) => (differences, implies),
            other => panic!("{at} has a measure, not {other:?}"),
        }
    }

    fn term(
        host: &mut Host,
        loaded: &Loaded,
        at: &str,
        objective: usize,
        term: usize,
    ) -> TermAnswer {
        host.term(loaded, &path(at), objective, term)
            .unwrap_or_else(|refused| panic!("{at} can be asked: {refused:?}"))
    }

    fn assert_term_millimetres(answer: &TermAnswer, expected: f64) {
        match answer {
            TermAnswer::Value(value) => {
                assert_millimetres(std::slice::from_ref(value), &[expected])
            }
            other => panic!("the term is {expected} mm, not {other:?}"),
        }
    }

    #[test]
    fn a_measure_holds_each_comparisons_difference_in_written_order_and_implies_the_verdict() {
        let mut host = Host::debugging();
        let loaded = loaded(&mut host, MEASURED, "M");
        let (differences, implies) = measured(&mut host, &loaded, "M/constraint[0]");
        assert_millimetres(&differences, &[2.0, -4.0]);
        assert_eq!(implies, ImpliedState::Satisfied);
        assert_eq!(
            host.answer(&loaded, &path("M/constraint[0]")),
            Ok(HostAnswer::Verdict(VerdictAnswer::Satisfied))
        );
        assert_eq!(
            host.measure(&loaded, &path("M/constraint[1]")),
            Ok(MeasureAnswer::None),
            "an enum comparison is no numeric comparison"
        );
        assert_eq!(
            host.answer(&loaded, &path("M/constraint[2]")),
            Ok(HostAnswer::Absent)
        );
        assert_eq!(
            host.measure(&loaded, &path("M/constraint[2]")),
            Ok(MeasureAnswer::Absent),
            "a constraint whose guard is false has a measure no more than a verdict"
        );
        assert_eq!(
            host.measure(&loaded, &path("M/constraint[3]")),
            Ok(MeasureAnswer::None),
            "a forall block's own path gives no verdict"
        );
        let (differences, implies) = measured(&mut host, &loaded, "M/constraint[3][0]");
        assert_millimetres(&differences, &[-1.0]);
        assert_eq!(implies, ImpliedState::Satisfied);
        assert!(host.take_reports().is_empty());
    }

    #[test]
    fn the_summary_reads_no_measure_and_is_answered_as_before() {
        let mut host = Host::new();
        let loaded = loaded(&mut host, MEASURED, "M");
        match host.answer(&loaded, &path("M/summary")) {
            Ok(HostAnswer::Summary(summary)) => assert_eq!(summary.totals(), Totals::default()),
            other => panic!("M's summary, not {other:?}"),
        }
        assert_eq!(host.body_runs().of_kind(MEASURE_KIND), 0);
        let _ = measured(&mut host, &loaded, "M/constraint[0]");
        assert_eq!(
            host.body_runs().of_kind(MEASURE_KIND),
            1,
            "a measure runs only when asked"
        );
    }

    #[test]
    fn each_term_of_each_objective_is_a_cell_of_its_own() {
        let mut host = Host::debugging();
        let loaded = loaded(&mut host, TERMS, "T");
        assert_term_millimetres(&term(&mut host, &loaded, "T", 0, 0), 3.0);
        assert_term_millimetres(&term(&mut host, &loaded, "T", 0, 1), 4.0);
        assert_term_millimetres(&term(&mut host, &loaded, "T", 1, 0), 8.0);
        assert!(host.take_reports().is_empty());
    }

    #[test]
    fn term_cells_are_not_read_by_the_summary_and_run_only_when_asked() {
        let mut host = Host::new();
        let loaded = loaded(&mut host, TERMS, "T");
        let _ = host.answer(&loaded, &path("T/summary"));
        let before = host.body_runs().of_kind("instances.cell");
        for (objective, at) in [(0, 0), (0, 1), (1, 0)] {
            let _ = term(&mut host, &loaded, "T", objective, at);
        }
        assert_eq!(host.body_runs().of_kind("instances.cell") - before, 3);
    }

    #[test]
    fn a_braces_objectives_term_is_answered_at_the_subs_instance() {
        let source = "structure def S { param w : Length = 2mm }\nstructure def B { sub s : S \
                      { minimize w } }\n";
        let mut host = Host::debugging();
        let loaded = loaded(&mut host, source, "B");
        assert_term_millimetres(&term(&mut host, &loaded, "B.s", 0, 0), 2.0);
        assert!(host.take_reports().is_empty());
    }

    #[test]
    fn a_term_reading_a_root_parameter_with_no_value_is_undefined_of_class_partial() {
        let source = "structure def U { param a : Length  minimize a }\n";
        let mut host = Host::debugging();
        let loaded = loaded(&mut host, source, "U");
        assert_eq!(
            term(&mut host, &loaded, "U", 0, 0),
            TermAnswer::Undefined(Class::Partial)
        );
    }

    #[test]
    fn a_term_the_instance_does_not_have_is_absent_never_a_panic() {
        let mut host = Host::debugging();
        let loaded = loaded(&mut host, TERMS, "T");
        assert_eq!(term(&mut host, &loaded, "T", 5, 0), TermAnswer::Absent);
        assert_eq!(term(&mut host, &loaded, "T", 0, 7), TermAnswer::Absent);
        assert!(host.take_reports().is_empty());
    }
}
