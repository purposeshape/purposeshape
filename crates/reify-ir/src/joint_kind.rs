//! The closed set of joint kinds and their kind facts: PRD
//! docs/prds/v0_6/kinematics-typed-kinds-and-mechanism-record.md §4 C1.

/// A joint kind, in the order the stdlib has always listed them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumCount)]
pub enum JointKind {
    Prismatic,
    Revolute,
    Coupling,
    Fixed,
    Cylindrical,
    Planar,
    Spherical,
}

impl JointKind {
    /// Every kind once, in variant order; its length is the variant count.
    pub const ALL: [JointKind; <JointKind as strum::EnumCount>::COUNT] = [
        JointKind::Prismatic,
        JointKind::Revolute,
        JointKind::Coupling,
        JointKind::Fixed,
        JointKind::Cylindrical,
        JointKind::Planar,
        JointKind::Spherical,
    ];

    /// The kind tag a joint value carries, e.g. `"prismatic"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            JointKind::Prismatic => "prismatic",
            JointKind::Revolute => "revolute",
            JointKind::Coupling => "coupling",
            JointKind::Fixed => "fixed",
            JointKind::Cylindrical => "cylindrical",
            JointKind::Planar => "planar",
            JointKind::Spherical => "spherical",
        }
    }

    /// The kinematic.ri structure that models this kind, e.g. `"Prismatic"`.
    // G-allow: C1 kind→structure name; consumer is δ #8831's compiler test pinning kinematic.ri DrivingJoint conformance to is_driving
    pub const fn nominal_type_name(self) -> &'static str {
        match self {
            JointKind::Prismatic => "Prismatic",
            JointKind::Revolute => "Revolute",
            JointKind::Coupling => "Coupling",
            JointKind::Fixed => "Fixed",
            JointKind::Cylindrical => "Cylindrical",
            JointKind::Planar => "Planar",
            JointKind::Spherical => "Spherical",
        }
    }

    /// The builtin constructors that build a joint of this kind.
    // G-allow: C1 constructor table; consumers are δ #8831's joint_ctor_result_type / JOINT_TYPED_FN_NAMES and ι #8836's eval_joints constructor arms
    pub const fn ctor_names(self) -> &'static [&'static str] {
        match self {
            JointKind::Prismatic => &["prismatic"],
            JointKind::Revolute => &["revolute"],
            JointKind::Coupling => &["couple", "gear", "screw", "rack_and_pinion"],
            JointKind::Fixed => &["fixed"],
            JointKind::Cylindrical => &["cylindrical"],
            JointKind::Planar => &["planar"],
            JointKind::Spherical => &["spherical"],
        }
    }

    /// Whether a joint of this kind is a driving joint with a bindable position.
    pub const fn is_driving(self) -> bool {
        match self {
            JointKind::Prismatic
            | JointKind::Revolute
            | JointKind::Cylindrical
            | JointKind::Planar
            | JointKind::Spherical => true,
            JointKind::Coupling | JointKind::Fixed => false,
        }
    }

    /// Manifold degrees of freedom of the joint's motion.
    pub const fn motion_dof(self) -> usize {
        match self {
            JointKind::Prismatic | JointKind::Revolute | JointKind::Coupling => 1,
            JointKind::Fixed => 0,
            JointKind::Cylindrical => 2,
            JointKind::Planar | JointKind::Spherical => 3,
        }
    }

    /// Number of `f64`s the joint's motion value occupies in a flat buffer;
    /// a spherical joint stores a 4-component quaternion for its 3 DOF.
    pub const fn storage_width(self) -> usize {
        match self {
            JointKind::Prismatic | JointKind::Revolute | JointKind::Coupling | JointKind::Fixed => {
                1
            }
            JointKind::Cylindrical => 2,
            JointKind::Planar => 3,
            JointKind::Spherical => 4,
        }
    }

    /// The position variant that carries a driving joint's bound position.
    // G-allow: C1 → C4 variant name; consumer is ι #8836's JointPosition codec
    pub const fn position_variant_name(self) -> Option<&'static str> {
        match self {
            JointKind::Prismatic => Some("PrismaticPosition"),
            JointKind::Revolute => Some("RevolutePosition"),
            JointKind::Cylindrical => Some("CylindricalPosition"),
            JointKind::Planar => Some("PlanarPosition"),
            JointKind::Spherical => Some("SphericalPosition"),
            JointKind::Coupling | JointKind::Fixed => None,
        }
    }

    /// Whether a joint cell of this kind can be associated with a relate-scope
    /// mount and receive its solved origin (reify-eval
    /// `relate_solve::mounted_joint_cell`). A coupling's constructor takes a
    /// parent joint, not a body datum, so it never can.
    // G-allow: consumer is δ #8831's is_motion_joint_cell_type (with from_nominal_type_name)
    pub const fn accepts_relate_mount(self) -> bool {
        match self {
            JointKind::Prismatic
            | JointKind::Revolute
            | JointKind::Fixed
            | JointKind::Cylindrical
            | JointKind::Planar
            | JointKind::Spherical => true,
            JointKind::Coupling => false,
        }
    }

    /// The kind whose [`as_str`](Self::as_str) tag is `s`.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<JointKind> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// The kind whose [`nominal_type_name`](Self::nominal_type_name) is `name`.
    // G-allow: consumer is δ #8831's is_motion_joint_cell_type
    pub fn from_nominal_type_name(name: &str) -> Option<JointKind> {
        Self::ALL
            .into_iter()
            .find(|k| k.nominal_type_name() == name)
    }

    /// The kind built by the builtin constructor `name`.
    // G-allow: consumers are δ #8831's joint_ctor_result_type and ι #8836's eval_joints constructor arms
    pub fn from_ctor_name(name: &str) -> Option<JointKind> {
        Self::ALL
            .into_iter()
            .find(|k| k.ctor_names().contains(&name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    struct Facts {
        kind: JointKind,
        as_str: &'static str,
        nominal_type_name: &'static str,
        ctor_names: &'static [&'static str],
        is_driving: bool,
        motion_dof: usize,
        storage_width: usize,
        position_variant_name: Option<&'static str>,
        accepts_relate_mount: bool,
    }

    /// Every kind with every fact, in variant order. Written by hand, so each
    /// method is pinned by something other than itself.
    const FACTS: [Facts; 7] = [
        Facts {
            kind: JointKind::Prismatic,
            as_str: "prismatic",
            nominal_type_name: "Prismatic",
            ctor_names: &["prismatic"],
            is_driving: true,
            motion_dof: 1,
            storage_width: 1,
            position_variant_name: Some("PrismaticPosition"),
            accepts_relate_mount: true,
        },
        Facts {
            kind: JointKind::Revolute,
            as_str: "revolute",
            nominal_type_name: "Revolute",
            ctor_names: &["revolute"],
            is_driving: true,
            motion_dof: 1,
            storage_width: 1,
            position_variant_name: Some("RevolutePosition"),
            accepts_relate_mount: true,
        },
        Facts {
            kind: JointKind::Coupling,
            as_str: "coupling",
            nominal_type_name: "Coupling",
            ctor_names: &["couple", "gear", "screw", "rack_and_pinion"],
            is_driving: false,
            motion_dof: 1,
            storage_width: 1,
            position_variant_name: None,
            accepts_relate_mount: false,
        },
        Facts {
            kind: JointKind::Fixed,
            as_str: "fixed",
            nominal_type_name: "Fixed",
            ctor_names: &["fixed"],
            is_driving: false,
            motion_dof: 0,
            storage_width: 1,
            position_variant_name: None,
            accepts_relate_mount: true,
        },
        Facts {
            kind: JointKind::Cylindrical,
            as_str: "cylindrical",
            nominal_type_name: "Cylindrical",
            ctor_names: &["cylindrical"],
            is_driving: true,
            motion_dof: 2,
            storage_width: 2,
            position_variant_name: Some("CylindricalPosition"),
            accepts_relate_mount: true,
        },
        Facts {
            kind: JointKind::Planar,
            as_str: "planar",
            nominal_type_name: "Planar",
            ctor_names: &["planar"],
            is_driving: true,
            motion_dof: 3,
            storage_width: 3,
            position_variant_name: Some("PlanarPosition"),
            accepts_relate_mount: true,
        },
        Facts {
            kind: JointKind::Spherical,
            as_str: "spherical",
            nominal_type_name: "Spherical",
            ctor_names: &["spherical"],
            is_driving: true,
            motion_dof: 3,
            storage_width: 4,
            position_variant_name: Some("SphericalPosition"),
            accepts_relate_mount: true,
        },
    ];

    #[test]
    fn all_lists_every_kind_once_in_variant_order() {
        let table_kinds: Vec<JointKind> = FACTS.iter().map(|row| row.kind).collect();
        assert_eq!(JointKind::ALL.to_vec(), table_kinds);
        assert_eq!(JointKind::ALL.len(), <JointKind as strum::EnumCount>::COUNT);
        let distinct: HashSet<JointKind> = JointKind::ALL.into_iter().collect();
        assert_eq!(distinct.len(), JointKind::ALL.len(), "ALL repeats a kind");
    }

    #[test]
    fn every_kind_fact_matches_the_table() {
        for row in &FACTS {
            let k = row.kind;
            assert_eq!(k.as_str(), row.as_str, "{k:?}.as_str()");
            assert_eq!(
                k.nominal_type_name(),
                row.nominal_type_name,
                "{k:?}.nominal_type_name()"
            );
            assert_eq!(k.ctor_names(), row.ctor_names, "{k:?}.ctor_names()");
            assert_eq!(k.is_driving(), row.is_driving, "{k:?}.is_driving()");
            assert_eq!(k.motion_dof(), row.motion_dof, "{k:?}.motion_dof()");
            assert_eq!(
                k.storage_width(),
                row.storage_width,
                "{k:?}.storage_width()"
            );
            assert_eq!(
                k.position_variant_name(),
                row.position_variant_name,
                "{k:?}.position_variant_name()"
            );
            assert_eq!(
                k.accepts_relate_mount(),
                row.accepts_relate_mount,
                "{k:?}.accepts_relate_mount()"
            );
        }
    }

    #[test]
    fn parsers_invert_their_name_methods() {
        for k in JointKind::ALL {
            assert_eq!(
                JointKind::from_str(k.as_str()),
                Some(k),
                "from_str of {k:?}"
            );
            assert_eq!(
                JointKind::from_nominal_type_name(k.nominal_type_name()),
                Some(k),
                "from_nominal_type_name of {k:?}"
            );
            for &ctor in k.ctor_names() {
                assert_eq!(
                    JointKind::from_ctor_name(ctor),
                    Some(k),
                    "from_ctor_name({ctor:?}) for {k:?}"
                );
            }
        }
    }

    #[test]
    fn parsers_reject_names_from_other_vocabularies() {
        for s in ["", "Prismatic", "couple", "world", "ball", "prismatic "] {
            assert_eq!(JointKind::from_str(s), None, "from_str({s:?})");
        }
        for name in [
            "",
            "prismatic",
            "Joint",
            "DrivingJoint",
            "Mechanism",
            "World",
        ] {
            assert_eq!(
                JointKind::from_nominal_type_name(name),
                None,
                "from_nominal_type_name({name:?})"
            );
        }
        for name in [
            "",
            "coupling",
            "Prismatic",
            "mechanism",
            "body",
            "world",
            "transform_at",
        ] {
            assert_eq!(
                JointKind::from_ctor_name(name),
                None,
                "from_ctor_name({name:?})"
            );
        }
    }

    #[test]
    fn ctor_names_name_the_ten_builtin_constructors() {
        let ctors: Vec<&str> = JointKind::ALL
            .into_iter()
            .flat_map(|k| k.ctor_names().iter().copied())
            .collect();
        assert_eq!(ctors.len(), 10, "{ctors:?}");
        let distinct: HashSet<&str> = ctors.iter().copied().collect();
        assert_eq!(
            distinct.len(),
            ctors.len(),
            "a ctor name repeats: {ctors:?}"
        );
    }

    #[test]
    fn driving_kinds_are_exactly_the_kinds_with_a_position_variant() {
        for k in JointKind::ALL {
            assert_eq!(
                k.is_driving(),
                k.position_variant_name().is_some(),
                "{k:?}: is_driving disagrees with position_variant_name"
            );
            if k.is_driving() {
                assert!(k.motion_dof() >= 1, "{k:?} drives but has no motion DOF");
            }
        }
    }
}
