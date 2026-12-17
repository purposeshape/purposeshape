//! The parameterized builtin type constructors, one row each, read by the type resolver and by name predicates.

use reify_core::Type;

/// How one type argument of a parameterized builtin is resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlotKind {
    /// A full type: the element of `List`/`Set`/`Map`/`Keyed`/`Option`, the
    /// domain and codomain of `Field`, the quantity of `Tensor`/`Matrix`.
    Type,
    /// A full type resolved with no dimension-kinded parameter in scope: the
    /// bound type of `Range`.
    TypeWithoutDimParams,
    /// The dimension slot of `Scalar`/`Vector3`/`Point3`.
    Quantity,
    /// An integer literal, named in diagnostics by this slot name: `Tensor`'s
    /// `rank` and `n`, `Matrix`'s `m` and `n`.
    IntLiteral(&'static str),
}

/// One resolved type argument of a parameterized builtin.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SlotValue {
    /// What a [`SlotKind::Type`], [`SlotKind::TypeWithoutDimParams`] or
    /// [`SlotKind::Quantity`] slot resolves to.
    Type(Type),
    /// What a [`SlotKind::IntLiteral`] slot resolves to.
    Int(usize),
}

/// A row's resolved slots, read in slot order by its `build` fn.
pub(crate) struct SlotValues {
    row: &'static str,
    next: usize,
    values: std::vec::IntoIter<SlotValue>,
}

impl SlotValues {
    /// The next slot, which must hold a type. Anything else is a table bug.
    fn ty(&mut self) -> Type {
        match self.take() {
            SlotValue::Type(ty) => ty,
            other => self.mismatch("a type", &other),
        }
    }

    /// The next slot, which must hold an integer. Anything else is a table bug.
    fn int(&mut self) -> usize {
        match self.take() {
            SlotValue::Int(n) => n,
            other => self.mismatch("an integer", &other),
        }
    }

    fn take(&mut self) -> SlotValue {
        self.next += 1;
        self.values.next().unwrap_or_else(|| {
            panic!(
                "parameterized builtin `{}`: build read slot {}, past its resolved slots",
                self.row,
                self.next - 1
            )
        })
    }

    fn mismatch(&self, expected: &str, got: &SlotValue) -> ! {
        panic!(
            "parameterized builtin `{}`: slot {} should hold {}, got {:?}",
            self.row,
            self.next - 1,
            expected,
            got
        )
    }
}

/// One parameterized builtin type constructor: its name, the kind of each of
/// its type arguments, and how its type is built from the resolved arguments.
pub(crate) struct ParamBuiltin {
    pub(crate) name: &'static str,
    pub(crate) slots: &'static [SlotKind],
    pub(crate) build: fn(SlotValues) -> Type,
}

impl ParamBuiltin {
    /// The number of type arguments this constructor takes.
    pub(crate) fn arity(&self) -> usize {
        self.slots.len()
    }

    /// This constructor's type, built from `values`, one per slot in order.
    pub(crate) fn instantiate(&self, values: Vec<SlotValue>) -> Type {
        (self.build)(SlotValues {
            row: self.name,
            next: 0,
            values: values.into_iter(),
        })
    }
}

/// Every parameterized builtin type constructor.
pub(crate) static PARAMETERIZED_BUILTIN_TYPES: &[ParamBuiltin] = &[
    ParamBuiltin {
        name: "List",
        slots: &[SlotKind::Type],
        build: |mut v| Type::List(Box::new(v.ty())),
    },
    ParamBuiltin {
        name: "Set",
        slots: &[SlotKind::Type],
        build: |mut v| Type::Set(Box::new(v.ty())),
    },
    ParamBuiltin {
        name: "Map",
        slots: &[SlotKind::Type, SlotKind::Type],
        build: |mut v| {
            let key = v.ty();
            let val = v.ty();
            Type::Map(Box::new(key), Box::new(val))
        },
    },
    ParamBuiltin {
        name: "Keyed",
        slots: &[SlotKind::Type],
        build: |mut v| Type::Keyed(Box::new(v.ty())),
    },
    ParamBuiltin {
        name: "Option",
        slots: &[SlotKind::Type],
        build: |mut v| Type::Option(Box::new(v.ty())),
    },
    ParamBuiltin {
        name: "Range",
        slots: &[SlotKind::TypeWithoutDimParams],
        build: |mut v| Type::Range(Box::new(v.ty())),
    },
    ParamBuiltin {
        name: "Scalar",
        slots: &[SlotKind::Quantity],
        build: |mut v| v.ty(),
    },
    ParamBuiltin {
        name: "Vector3",
        slots: &[SlotKind::Quantity],
        build: |mut v| Type::vec3(v.ty()),
    },
    ParamBuiltin {
        name: "Point3",
        slots: &[SlotKind::Quantity],
        build: |mut v| Type::point3(v.ty()),
    },
    ParamBuiltin {
        name: "Tensor",
        slots: &[
            SlotKind::IntLiteral("rank"),
            SlotKind::IntLiteral("n"),
            SlotKind::Type,
        ],
        build: |mut v| {
            let rank = v.int();
            let n = v.int();
            Type::tensor(rank, n, v.ty())
        },
    },
    ParamBuiltin {
        name: "Matrix",
        slots: &[
            SlotKind::IntLiteral("m"),
            SlotKind::IntLiteral("n"),
            SlotKind::Type,
        ],
        build: |mut v| {
            let m = v.int();
            let n = v.int();
            Type::matrix(m, n, v.ty())
        },
    },
    ParamBuiltin {
        name: "Field",
        slots: &[SlotKind::Type, SlotKind::Type],
        build: |mut v| {
            let domain = v.ty();
            let codomain = v.ty();
            Type::Field {
                domain: Box::new(domain),
                codomain: Box::new(codomain),
            }
        },
    },
];

/// The parameterized builtin named `name`, if there is one.
pub(crate) fn parameterized_builtin(name: &str) -> Option<&'static ParamBuiltin> {
    PARAMETERIZED_BUILTIN_TYPES
        .iter()
        .find(|row| row.name == name)
}

/// Whether `name` is a parameterized builtin type constructor.
pub(crate) fn is_parameterized_builtin_name(name: &str) -> bool {
    parameterized_builtin(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn row_names_are_unique() {
        let mut seen = HashSet::new();
        for row in PARAMETERIZED_BUILTIN_TYPES {
            assert!(seen.insert(row.name), "duplicate row `{}`", row.name);
        }
    }

    #[test]
    fn every_row_is_found_by_its_name() {
        for row in PARAMETERIZED_BUILTIN_TYPES {
            let found = parameterized_builtin(row.name)
                .unwrap_or_else(|| panic!("row `{}` not found by name", row.name));
            assert!(std::ptr::eq(found, row), "`{}` found another row", row.name);
            assert!(is_parameterized_builtin_name(row.name));
        }
    }

    #[test]
    fn names_outside_the_table_are_not_recognised() {
        for name in ["Bool", "Real", "Geometry", "Length", "Vector", "list", ""] {
            assert!(
                parameterized_builtin(name).is_none(),
                "`{name}` must not be a row"
            );
            assert!(
                !is_parameterized_builtin_name(name),
                "`{name}` must not be recognised"
            );
        }
    }

    /// Each row's build reads exactly the values its slot kinds describe, in
    /// order: a mismatch between `slots` and `build` panics here.
    #[test]
    fn every_row_builds_from_values_of_its_slot_kinds() {
        for row in PARAMETERIZED_BUILTIN_TYPES {
            let values = row
                .slots
                .iter()
                .map(|kind| match kind {
                    SlotKind::IntLiteral(_) => SlotValue::Int(3),
                    SlotKind::Type | SlotKind::TypeWithoutDimParams | SlotKind::Quantity => {
                        SlotValue::Type(Type::dimensionless_scalar())
                    }
                })
                .collect();
            let _ = row.instantiate(values);
        }
    }
}
