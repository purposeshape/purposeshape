//! Exclusive sections in flight: each started on its resource's thread for
//! one task, and what it gave once it has finished.

use std::any::TypeId;
use std::collections::{BTreeMap, VecDeque};

use crate::cancel::Cancel;
use crate::failure::{OutsideFailure, ResourceDeath};
use crate::fingerprint::{Canon, Described, Fingerprinted, Serial};
use crate::index::NodeKey;
use crate::job::{Product, SectionFault};
use crate::mailbox::SectionAsk;
use crate::resource::{Resources, Unstarted};

/// A section started and not yet delivered.
struct Started {
    key: NodeKey,
    resource: TypeId,
    resource_name: &'static str,
}

/// A finished section, for the task that started it: its product, or the
/// failure outside the inputs that task's node ends with.
pub(crate) struct Delivery {
    pub key: NodeKey,
    pub serial: u64,
    pub product: Result<Product, OutsideFailure>,
}

/// The sections started and not yet delivered, each with the task that
/// started it, and those of them that have finished, in order of arrival.
#[derive(Default)]
pub(crate) struct InFlight {
    started: BTreeMap<u64, Started>,
    finished: VecDeque<(u64, Result<Product, SectionFault>)>,
}

impl InFlight {
    pub fn running(&self) -> usize {
        self.started.len()
    }

    /// Queues the section task `key` asked for, returning its serial. An
    /// `Err` is the failure the task's node ends with.
    pub fn start(
        &mut self,
        key: &NodeKey,
        ask: SectionAsk,
        cancel: Cancel,
        resources: &mut Resources,
    ) -> Result<u64, OutsideFailure> {
        let SectionAsk {
            resource,
            resource_name,
            job,
        } = ask;
        let serial =
            resources
                .start(resource, cancel, job)
                .map_err(|unstarted| match unstarted {
                    Unstarted::NoResource => OutsideFailure::NoResource {
                        resource: resource_name,
                    },
                    Unstarted::Dead(death) => OutsideFailure::ResourceDead {
                        resource: resource_name,
                        death,
                    },
                })?;
        let started = Started {
            key: *key,
            resource,
            resource_name,
        };
        self.started.insert(serial, started);
        Ok(serial)
    }

    pub fn arrived(&mut self, serial: u64, product: Result<Product, SectionFault>) {
        self.finished.push_back((serial, product));
    }

    /// The earliest finished section, no longer in flight. A report that
    /// its resource died marks the resource dead.
    pub fn deliver(&mut self, resources: &mut Resources) -> Option<Delivery> {
        let latest = self.finished.len() > 1 && crate::scratch_acts("s1");
        let (serial, product) = match latest {
            true => self.finished.pop_back()?,
            false => self.finished.pop_front()?,
        };
        let started = self
            .started
            .remove(&serial)
            .expect("a section reports once, after it was started");
        let product = product.map_err(|fault| match fault {
            SectionFault::Panicked { message } => {
                let death = ResourceDeath::SectionPanicked {
                    message: message.clone(),
                };
                if !crate::scratch_acts("s2") {
                    resources.mark_dead(started.resource, death);
                }
                OutsideFailure::SectionPanicked {
                    resource: started.resource_name,
                    message,
                }
            }
            SectionFault::Dead(death) => {
                resources.mark_dead(started.resource, death.clone());
                OutsideFailure::ResourceDead {
                    resource: started.resource_name,
                    death,
                }
            }
        });
        Some(Delivery {
            key: started.key,
            serial,
            product,
        })
    }

    /// The task that started section `serial`, while it is in flight.
    pub fn starter(&self, serial: u64) -> Option<&NodeKey> {
        self.started.get(&serial).map(|started| &started.key)
    }
}

/// The sections in flight, by rank, each with its task and resource. Which
/// of them have finished, and a partial or note one sent that the core has
/// not taken, is the resource threads' progress: a turn takes those in
/// without blocking, so two cores with one fingerprint differ there only as
/// one core differs from itself. Only a wait or a drain hands a section
/// over, the earliest first, blocking until it has arrived.
impl Fingerprinted for InFlight {
    fn describe(&self, canon: &mut Canon) -> Described {
        let InFlight {
            started,
            finished: _,
        } = self;
        canon.sequence(started.iter(), |canon, (serial, started)| {
            let Started {
                key,
                resource,
                resource_name: _,
            } = started;
            canon.serial(Serial::Section(*serial)).item(key)?;
            canon.type_id(*resource);
            Ok(())
        })
    }
}
