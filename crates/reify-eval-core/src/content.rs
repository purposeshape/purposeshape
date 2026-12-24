//! The content of an outcome (contract 5.2): what a reader sees of it,
//! hashed. Every content the core uses is computed here.

use crate::declaration::Declaration;
use crate::declared_children::ChildDeclarations;
use crate::erased_kind::ErasedKind;
use crate::failure::{Failure, Panicked};
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::hash::{Encoder, Hash128};
use crate::input::Input;
use crate::nonce::Unique;
use crate::outcome::{Erased, Outcome, tagged_content};
use crate::substitution::Substitution;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Content(Hash128);

impl Content {
    /// A snapshot input or a constant: its host-given content, by the rule
    /// for a value hashed by value.
    pub fn of_input(input: &Input) -> Self {
        Self(input.tagged_content())
    }

    /// The content `kind` hashes `outcome`, which a body of it produced,
    /// by: none for a failure or absent, and for a value its kind does not
    /// hash by value; the panic, where the kind's `content` panicked. It is
    /// the `leaf` `of_produced` and `of_deterministic` take.
    pub fn leaf_of(
        outcome: &Outcome<Erased>,
        kind: &dyn ErasedKind,
    ) -> Result<Option<Hash128>, Panicked> {
        match outcome {
            Outcome::Value(value) => kind.content(&**value),
            Outcome::Failure(_) | Outcome::Absent => Ok(None),
        }
    }

    /// What a body produced, whose chain of reads ended at the key hashed
    /// as `key`, with `leaf`, the content its kind hashes it by
    /// (`leaf_of`). A value the kind does not hash by value has a content
    /// made of that key and of what else it is `unique` to: the key alone
    /// where the result was claimed deterministic, and the nonce of its run
    /// too where it was not (contract 5.2).
    pub fn of_produced(
        outcome: &Outcome<Erased>,
        leaf: Option<Hash128>,
        key: Hash128,
        unique: Unique,
    ) -> Self {
        match outcome {
            Outcome::Value(value) => match leaf {
                Some(leaf) => Self(tagged_content(&**value, leaf)),
                None => Self::keyed(key, unique),
            },
            Outcome::Failure(failure) => Self::of_failure(failure),
            Outcome::Absent => Self::absent(),
        }
    }

    /// What a body produced at the key hashed as `key`, with `leaf`, the
    /// content its kind hashes it by (`leaf_of`), as the content it has
    /// where it is claimed deterministic: by value where the kind hashes
    /// it by value, and of the key alone otherwise. Two results claimed
    /// deterministic are compared by it, so a value not hashed by value is
    /// never seen to differ (contract 5.6).
    pub fn of_deterministic(
        outcome: &Outcome<Erased>,
        leaf: Option<Hash128>,
        key: Hash128,
    ) -> Self {
        Self::of_produced(outcome, leaf, key, Unique::ToKey)
    }

    fn keyed(key: Hash128, unique: Unique) -> Self {
        match unique {
            Unique::ToKey => Self(Encoder::new("content.keyed").hash(key).finish()),
            Unique::ToRun(nonce) => {
                let mut encoder = Encoder::new("content.keyed.once");
                encoder.hash(key);
                nonce.encode(&mut encoder);
                Self(encoder.finish())
            }
        }
    }

    /// An outcome a view supposes, by the rule for the outcome it is: a
    /// value has its given content, as a snapshot input's.
    pub fn of_supposed(supposed: &Outcome<Input>) -> Self {
        match supposed {
            Outcome::Value(input) => Self::of_input(input),
            Outcome::Failure(failure) => Self::of_failure(failure),
            Outcome::Absent => Self::absent(),
        }
    }

    /// What a view supposes: each ref with the content of the outcome
    /// supposed there, in order.
    pub fn of_substitution(substitution: &Substitution) -> Self {
        let mut encoder = Encoder::new("content.substitution");
        encoder.sequence(substitution.items(), |encoder, (r, supposed)| {
            r.encode(encoder);
            encoder.hash(Self::of_supposed(supposed).hash());
        });
        Self(encoder.finish())
    }

    /// A node's declaration: what it says, as its content hashes it.
    pub fn of_declaration(declaration: &Declaration) -> Self {
        let content = declaration.content();
        Self(Encoder::new("content.declaration").hash(content).finish())
    }

    /// The children a run declared, each step with its declaration's
    /// content, in the order of steps (contract 7.1).
    pub fn of_children(children: &ChildDeclarations) -> Self {
        let mut encoder = Encoder::new("content.children");
        encoder.sequence(children.iter(), |encoder, (step, declaration)| {
            step.encode(encoder);
            encoder.hash(declaration.content());
        });
        Self(encoder.finish())
    }

    pub fn of_failure(failure: &Failure) -> Self {
        let mut encoder = Encoder::new("content.failure");
        failure.encode(&mut encoder);
        Self(encoder.finish())
    }

    pub fn absent() -> Self {
        Self(Encoder::new("content.absent").finish())
    }

    pub fn hash(self) -> Hash128 {
        self.0
    }
}

impl Fingerprinted for Content {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.hash(self.0);
        Ok(())
    }
}
