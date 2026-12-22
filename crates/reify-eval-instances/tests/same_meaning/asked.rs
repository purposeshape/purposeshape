//! One fresh host asked for some paths of one program, each in a request of
//! its own, in the order given.

use std::collections::HashMap;

use reify_core::InstancePath;
use reify_eval_instances::{BodyRuns, DemandError, Host, HostAnswer, Loaded};

use crate::program::Compiled;

/// What asking one path gave.
pub type Asked = Result<HostAnswer, DemandError>;

/// The id text of the solve crate's solve kind, whose body runs are the
/// reference's solves.
pub const SOLVE_KIND: &str = reify_eval_solve::kind_ids::SOLVE.0;

/// What one fresh host answered at each path it was asked.
pub struct Run {
    answers: HashMap<InstancePath, Asked>,
    /// The bodies the host ran for them, by kind.
    pub body_runs: BodyRuns,
}

impl Run {
    /// How many solve bodies the host ran.
    pub fn solves(&self) -> u64 {
        self.body_runs.of_kind(SOLVE_KIND)
    }

    /// The answer at `path`.
    ///
    /// # Panics
    ///
    /// If the run was not asked for `path`.
    pub fn at(&self, path: &InstancePath) -> &Asked {
        self.answers
            .get(path)
            .unwrap_or_else(|| panic!("the run was not asked for `{path}`"))
    }
}

/// `program` loaded on a fresh host and asked for each of `paths` in order;
/// or what the host's core reported of itself meanwhile, which is a fault of
/// the core and no answer.
pub fn asked<'p>(
    program: &Compiled,
    paths: impl IntoIterator<Item = &'p InstancePath>,
) -> Result<Run, String> {
    let (mut host, loaded) = program.loaded();
    let answers = paths
        .into_iter()
        .map(|path| (path.clone(), host.answer(&loaded, path)))
        .collect();
    quiet(&mut host)?;
    Ok(Run {
        answers,
        body_runs: host.body_runs(),
    })
}

/// A host being asked path after path, which counts the bodies each ask
/// ran.
pub struct Asking {
    host: Host,
    loaded: Loaded,
}

impl Asking {
    pub fn of(program: &Compiled) -> Self {
        let (host, loaded) = program.loaded();
        Self { host, loaded }
    }

    /// The answer at `path`, and the bodies the host ran to give it.
    pub fn ask(&mut self, path: &InstancePath) -> (Asked, BodyRuns) {
        let before = self.host.body_runs();
        let answer = self.host.answer(&self.loaded, path);
        (answer, self.host.body_runs().since(&before))
    }

    /// Nothing, where the host's core reported nothing of itself.
    pub fn quiet(&mut self) -> Result<(), String> {
        quiet(&mut self.host)
    }
}

fn quiet(host: &mut Host) -> Result<(), String> {
    let reports = host.take_reports();
    if reports.is_empty() {
        Ok(())
    } else {
        Err(format!("the host's core reported of itself: {reports:?}"))
    }
}
