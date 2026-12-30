//! A case: a design's initial inputs and the host events run on it.
//! Snapshot 0 holds the initial inputs, each edit adds the next snapshot,
//! and every event names the snapshot it acts on by its index, so an edit
//! or an evaluation can start from any earlier snapshot. A replacement of
//! a request's demand names the request by the index of the event that
//! opened it, the first of two an event opened together.

use super::design::{Inputs, Key, ModelPath, Val};

#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub inputs: Inputs,
    pub events: Vec<HostEvent>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    /// A new snapshot: snapshot `from` with each `Some` set and each
    /// `None` removed.
    Edit {
        from: usize,
        changes: Vec<(Key, Option<Val>)>,
    },
    /// A request for `paths` on snapshot `on`, run until the core is idle,
    /// given a budget of `budget` paths resolved, or none for no bound.
    Evaluate {
        on: usize,
        paths: Vec<ModelPath>,
        budget: Option<u64>,
        then: Then,
    },
    /// Two requests, `first` opened and then `second` before the core takes
    /// a turn, then run until the core is idle.
    Together {
        first: Opening,
        second: Opening,
        /// What becomes of both.
        then: Then,
    },
    /// A request for `paths` on snapshot `on`, given `turns` turns.
    Drive {
        on: usize,
        paths: Vec<ModelPath>,
        turns: u8,
        then: Then,
    },
    /// The request the Evaluate or the Drive at event `of` opened, or the
    /// first of a Together there, has its demand replaced by `paths`, and
    /// the core runs until it is idle; nothing happens if that request has
    /// ended.
    Replace { of: usize, paths: Vec<ModelPath> },
    /// The host trims the store (`Core::trim`), then drains the core.
    Trim,
    /// The session core's toy kernel is armed to fail the last step of the
    /// next `runs` slow runs outside the inputs (contract 9: "a section that
    /// ran out of memory"); the core takes no turn. No other core is ever
    /// armed.
    Fault { runs: u8 },
}

/// A request as it is opened.
#[derive(Debug, Clone, PartialEq)]
pub struct Opening {
    pub on: usize,
    /// The paths it demands, each at its priority, 0 the lowest.
    pub paths: Vec<(ModelPath, u32)>,
    /// The paths it may have resolved; none for no bound.
    pub budget: Option<u64>,
}

impl Opening {
    /// A request for `paths` on snapshot `on`, each at the lowest priority,
    /// within `budget`.
    pub fn at_the_lowest(on: usize, paths: &[ModelPath], budget: Option<u64>) -> Self {
        Self {
            on,
            paths: paths.iter().map(|path| (path.clone(), 0)).collect(),
            budget,
        }
    }

    /// The paths it demands.
    pub fn demanded(&self) -> Vec<ModelPath> {
        self.paths.iter().map(|(path, _)| path.clone()).collect()
    }

    /// The same request, demanding only the paths `keep` holds for.
    pub fn keeping(&self, keep: impl Fn(&ModelPath) -> bool) -> Self {
        let mut kept = self.clone();
        kept.paths.retain(|(path, _)| keep(path));
        kept
    }
}

impl HostEvent {
    /// The requests the event opens and runs until the core is idle, in
    /// order: an Evaluate's, or a Together's two.
    pub fn evaluated(&self) -> Vec<Opening> {
        match self {
            HostEvent::Evaluate {
                on, paths, budget, ..
            } => vec![Opening::at_the_lowest(*on, paths, *budget)],
            HostEvent::Together { first, second, .. } => vec![first.clone(), second.clone()],
            HostEvent::Edit { .. }
            | HostEvent::Drive { .. }
            | HostEvent::Replace { .. }
            | HostEvent::Trim
            | HostEvent::Fault { .. } => Vec::new(),
        }
    }
}

impl Case {
    /// The inputs of each snapshot, by index: the initial inputs, then
    /// each Edit applied to the inputs of the snapshot it starts from.
    pub fn snapshots(&self) -> Vec<Inputs> {
        let mut snapshots = vec![self.inputs.clone()];
        for event in &self.events {
            if let HostEvent::Edit { from, changes } = event {
                let next = edited(&snapshots[*from], changes);
                snapshots.push(next);
            }
        }
        snapshots
    }

    /// Whether every event names a snapshot made before it.
    pub fn names_made_snapshots(&self) -> bool {
        let mut made = 1;
        for event in &self.events {
            match event {
                HostEvent::Edit { from, .. } if *from < made => made += 1,
                HostEvent::Evaluate { on, .. } | HostEvent::Drive { on, .. } if *on < made => {}
                HostEvent::Together { first, second, .. }
                    if first.on < made && second.on < made => {}
                HostEvent::Replace { .. } | HostEvent::Trim | HostEvent::Fault { .. } => {}
                _ => return false,
            }
        }
        true
    }

    /// Whether every Replace names an Evaluate, a Together or a Drive
    /// before it.
    pub fn names_opened_requests(&self) -> bool {
        let opens = |event: &HostEvent| {
            matches!(event, HostEvent::Drive { .. }) || !event.evaluated().is_empty()
        };
        self.events
            .iter()
            .enumerate()
            .all(|(at, event)| match event {
                HostEvent::Replace { of, .. } => *of < at && opens(&self.events[*of]),
                _ => true,
            })
    }

    /// The case with each input `drop_key` holds for taken out, initially
    /// and from every edit, and each demanded path `drop_path` holds for
    /// taken out of every event: the case without what one feature drew.
    pub fn without(
        &self,
        drop_key: impl Fn(&Key) -> bool,
        drop_path: impl Fn(&ModelPath) -> bool,
    ) -> Case {
        let kept = |paths: &[ModelPath]| -> Vec<ModelPath> {
            paths
                .iter()
                .filter(|path| !drop_path(path))
                .cloned()
                .collect()
        };
        let inputs = self
            .inputs
            .iter()
            .filter(|(key, _)| !drop_key(key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let events = self
            .events
            .iter()
            .map(|event| match event {
                HostEvent::Edit { from, changes } => HostEvent::Edit {
                    from: *from,
                    changes: changes
                        .iter()
                        .filter(|(key, _)| !drop_key(key))
                        .cloned()
                        .collect(),
                },
                HostEvent::Evaluate {
                    on,
                    paths,
                    budget,
                    then,
                } => HostEvent::Evaluate {
                    on: *on,
                    paths: kept(paths),
                    budget: *budget,
                    then: *then,
                },
                HostEvent::Together {
                    first,
                    second,
                    then,
                } => HostEvent::Together {
                    first: first.keeping(|path| !drop_path(path)),
                    second: second.keeping(|path| !drop_path(path)),
                    then: *then,
                },
                HostEvent::Drive {
                    on,
                    paths,
                    turns,
                    then,
                } => HostEvent::Drive {
                    on: *on,
                    paths: kept(paths),
                    turns: *turns,
                    then: *then,
                },
                HostEvent::Replace { of, paths } => HostEvent::Replace {
                    of: *of,
                    paths: kept(paths),
                },
                HostEvent::Trim => HostEvent::Trim,
                HostEvent::Fault { runs } => HostEvent::Fault { runs: *runs },
            })
            .collect();
        Case { inputs, events }
    }

    /// Every path an event demands.
    pub fn demanded(&self) -> impl Iterator<Item = &ModelPath> {
        self.events.iter().flat_map(|event| match event {
            HostEvent::Edit { .. } | HostEvent::Trim | HostEvent::Fault { .. } => Vec::new(),
            HostEvent::Evaluate { paths, .. }
            | HostEvent::Drive { paths, .. }
            | HostEvent::Replace { paths, .. } => paths.iter().collect(),
            HostEvent::Together { first, second, .. } => {
                let both = first.paths.iter().chain(&second.paths);
                both.map(|(path, _)| path).collect()
            }
        })
    }
}

/// `inputs` with each `Some` in `changes` set and each `None` removed.
pub fn edited(inputs: &Inputs, changes: &[(Key, Option<Val>)]) -> Inputs {
    let mut next = inputs.clone();
    for (key, value) in changes {
        match value {
            Some(value) => next.insert(key.clone(), value.clone()),
            None => next.remove(key),
        };
    }
    next
}

/// What becomes of a request once its event is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    Leave,
    End,
}

mod tests {
    use super::super::design::{Inputs, int, named, path};
    use super::{Case, HostEvent, Opening, Then};

    fn case(events: Vec<HostEvent>) -> Case {
        Case {
            inputs: Inputs::new(),
            events,
        }
    }

    fn edit(from: usize, x: Option<i64>) -> HostEvent {
        HostEvent::Edit {
            from,
            changes: vec![(named("x"), x.map(int))],
        }
    }

    fn evaluate(on: usize) -> HostEvent {
        HostEvent::Evaluate {
            on,
            paths: vec![path("c", [])],
            budget: None,
            then: Then::End,
        }
    }

    fn drive(on: usize) -> HostEvent {
        HostEvent::Drive {
            on,
            paths: vec![path("c", [])],
            turns: 0,
            then: Then::Leave,
        }
    }

    /// A request for c on snapshot `first` and one for e on `second`,
    /// opened together.
    fn together(first: usize, second: usize) -> HostEvent {
        let opening = |on, name| Opening::at_the_lowest(on, &[path(name, [])], None);
        HostEvent::Together {
            first: opening(first, "c"),
            second: opening(second, "e"),
            then: Then::Leave,
        }
    }

    fn replace(of: usize) -> HostEvent {
        HostEvent::Replace {
            of,
            paths: vec![path("d", [])],
        }
    }

    #[test]
    fn events_on_snapshots_made_before_them_name_made_snapshots() {
        let events = vec![
            evaluate(0),
            edit(0, Some(1)),
            drive(1),
            edit(1, Some(2)),
            evaluate(2),
            edit(0, None),
            evaluate(3),
        ];
        assert!(case(events).names_made_snapshots());
    }

    #[test]
    fn a_request_on_a_snapshot_no_edit_has_made_yet_names_none() {
        assert!(!case(vec![evaluate(1), edit(0, Some(1))]).names_made_snapshots());
        assert!(!case(vec![drive(1), edit(0, Some(1))]).names_made_snapshots());
    }

    #[test]
    fn an_edit_from_a_snapshot_not_made_yet_names_none() {
        assert!(!case(vec![edit(1, Some(1))]).names_made_snapshots());
        assert!(!case(vec![edit(0, Some(1)), edit(2, Some(2))]).names_made_snapshots());
    }

    #[test]
    fn each_edit_applies_to_the_snapshot_it_starts_from() {
        let mut started = case(vec![edit(0, Some(2)), edit(0, None), edit(1, Some(3))]);
        started.inputs.insert(named("x"), int(1));
        let x = |inputs: &Inputs| inputs.get(&named("x")).cloned();
        let snapshots = started.snapshots();
        let seen: Vec<_> = snapshots.iter().map(x).collect();
        assert_eq!(seen, [Some(int(1)), Some(int(2)), None, Some(int(3))]);
    }

    #[test]
    fn a_replace_naming_an_earlier_evaluate_or_drive_names_an_opened_request() {
        assert!(case(vec![evaluate(0), replace(0)]).names_opened_requests());
        let events = vec![
            drive(0),
            edit(0, Some(1)),
            evaluate(1),
            replace(0),
            replace(2),
        ];
        assert!(case(events).names_opened_requests());
    }

    #[test]
    fn a_replace_naming_a_later_event_itself_an_edit_or_a_replace_names_none() {
        assert!(!case(vec![replace(1), evaluate(0)]).names_opened_requests());
        assert!(!case(vec![replace(0)]).names_opened_requests());
        assert!(!case(vec![edit(0, Some(1)), replace(0)]).names_opened_requests());
        assert!(!case(vec![evaluate(0), replace(0), replace(1)]).names_opened_requests());
    }

    #[test]
    fn each_of_two_requests_opened_together_names_its_snapshot_and_demands_its_paths() {
        assert!(case(vec![edit(0, None), together(0, 1)]).names_made_snapshots());
        assert!(!case(vec![together(0, 1), edit(0, None)]).names_made_snapshots());
        assert!(!case(vec![together(1, 0), edit(0, None)]).names_made_snapshots());

        let replaced = case(vec![together(0, 0), replace(0)]);
        assert!(replaced.names_opened_requests());
        let demanded: Vec<_> = replaced.demanded().cloned().collect();
        assert_eq!(demanded, [path("c", []), path("e", []), path("d", [])]);
        assert!(!case(vec![edit(0, None), together(0, 0), replace(0)]).names_opened_requests());
    }

    #[test]
    fn a_replace_names_no_snapshot_and_demands_its_paths() {
        let replaced = case(vec![evaluate(0), replace(0), edit(0, None), drive(1)]);
        assert!(replaced.names_made_snapshots());
        let demanded: Vec<_> = replaced.demanded().cloned().collect();
        assert_eq!(demanded, [path("c", []), path("d", []), path("c", [])]);
    }
}
