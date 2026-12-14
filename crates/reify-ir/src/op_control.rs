#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn snapshot(phase: &str, step: f64) -> OpProgress {
        OpProgress {
            phase: phase.to_string(),
            step,
            step_max: 10.0,
            fraction: step / 10.0,
            elapsed: Duration::from_millis(step as u64),
        }
    }

    #[test]
    fn a_cancel_through_one_handle_clone_latches_every_clone() {
        let handle = CancellationHandle::new();
        let clone = handle.clone();
        assert!(!handle.is_cancelled());
        assert!(!clone.is_cancelled());

        clone.cancel();

        assert!(handle.is_cancelled());
        assert!(clone.is_cancelled());
        clone.cancel();
        assert!(handle.is_cancelled(), "a second cancel leaves the latch set");
    }

    #[test]
    fn op_control_clones_share_the_cancel_flag_and_the_progress_cell() {
        let control = OpControl::new();
        let clone = control.clone();
        assert!(!control.is_cancelled());

        clone.progress.publish(snapshot("Intersect faces", 3.0));
        let (_, seen) = control
            .progress
            .latest()
            .expect("a publish through one clone is read through the other");
        assert_eq!(seen, snapshot("Intersect faces", 3.0));

        control.cancel.cancel();
        assert!(clone.is_cancelled());
    }

    #[test]
    fn each_publish_advances_the_sequence_and_latest_is_the_newest_snapshot() {
        let cell = OpProgressCell::default();
        assert_eq!(cell.latest(), None);

        cell.publish(snapshot("Build splits", 1.0));
        let (first_seq, first) = cell.latest().expect("published once");
        assert_eq!(first, snapshot("Build splits", 1.0));

        cell.publish(snapshot("Build result", 2.0));
        let (second_seq, second) = cell.latest().expect("published twice");
        assert_eq!(second_seq, first_seq + 1);
        assert_eq!(second, snapshot("Build result", 2.0));
    }

    #[test]
    fn with_cancel_shares_the_given_handle() {
        let handle = CancellationHandle::new();
        let control = OpControl::with_cancel(handle.clone());
        assert!(!control.is_cancelled());

        handle.cancel();

        assert!(control.is_cancelled());
    }
}
