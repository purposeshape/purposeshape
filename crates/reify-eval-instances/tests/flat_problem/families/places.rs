//! Each way a reference in a constraint names a place: an argument, in
//! the call form and the braces form; a default; a value written in
//! braces, a parameter with a default that braces give another value,
//! read by the sub's own constraint and by the owner; the writer's name
//! read by a braces constraint, the writer below the owner and outside
//! it; an element of a collection read by index; entries of a keyed
//! collection read by key, the part unable to reach them (the value
//! route), an entry given an expression of the unknown in braces (the cell
//! route), and an entry given the unknown in braces (the alias route,
//! through the writer's unknown); a member of a written sub, one and two
//! levels down; an
//! expression named by a `let` first, one, two, and a `let` holding a
//! comparison; and a named function of the unknown, calling another named
//! function, and with a `let` in its body, of the unknown and a value.

use crate::case::Case;
use crate::design::{Design, Literal::Mm};

const PLATE_T: &str = "structure def Plate { param t : Length   constraint t <= 30mm }\n";

const PLATE_W_DEFAULT: &str = "structure def Plate { param t : Length   param w : Length = t * 2   \
                               constraint w <= 30mm }\n";

const PLATE_W_PLUS: &str = "structure def Plate { param t : Length   param w : Length = t + 10mm   \
                            constraint w <= 30mm }\n";

const VENT: &str = "structure def Vent { param w : Length = 2mm }\n";

pub fn cases() -> Vec<Case> {
    let mut cases = arguments();
    cases.extend(writers());
    cases.extend(elements());
    cases.extend(members_lets_and_functions());
    cases
}

fn arguments() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "a call-form argument, an expression of the unknown",
                "Asm",
                format!(
                    "{PLATE_T}structure def Asm {{ let u : Length = {{u}}   constraint u >= 4mm   \
                     sub d = Plate(t: u * 2)   constraint self.d.t <= 40mm }}"
                ),
            )
            .unknown("u", "Asm.u", &[Mm(3.0), Mm(4.0), Mm(10.0), Mm(15.0), Mm(16.0)]),
        ),
        Case::stating(
            Design::new(
                "a braces argument, an expression of the unknown",
                "Asm",
                format!(
                    "{PLATE_T}structure def Asm {{ let u : Length = {{u}}   constraint u >= 4mm   \
                     sub d : Plate {{ t = u * 2 }}   constraint self.d.t <= 40mm }}"
                ),
            )
            .unknown("u", "Asm.u", &[Mm(3.0), Mm(4.0), Mm(10.0), Mm(15.0), Mm(16.0)]),
        ),
        Case::stating(
            Design::new(
                "a default reading a braces argument",
                "Asm",
                format!(
                    "{PLATE_W_DEFAULT}structure def Asm {{ let u : Length = {{u}}   \
                     sub d : Plate {{ t = u }}   constraint self.d.w >= 12mm }}"
                ),
            )
            .unknown("u", "Asm.u", &[Mm(5.0), Mm(6.0), Mm(10.0), Mm(15.0), Mm(16.0)]),
        ),
        Case::stating(
            Design::new(
                "a default overridden in braces by an expression of the unknown",
                "Asm",
                format!(
                    "{PLATE_W_PLUS}structure def Asm {{ let u : Length = {{u}}   \
                     sub d : Plate {{ t = u   w = u * 2 }}   constraint self.d.w >= 12mm }}"
                ),
            )
            .unknown("u", "Asm.u", &[Mm(4.0), Mm(6.0), Mm(10.0), Mm(15.0), Mm(18.0)]),
        ),
        Case::stating(
            Design::new(
                "a default overridden in braces by a value in another unit",
                "Asm",
                format!(
                    "{PLATE_W_PLUS}structure def Asm {{ let u : Length = {{u}}   constraint u >= 5mm   \
                     sub d : Plate {{ t = 1mm   w = 2cm }}   constraint u + self.d.w <= 35mm }}"
                ),
            )
            .unknown("u", "Asm.u", &[Mm(4.0), Mm(5.0), Mm(10.0), Mm(15.0), Mm(20.0)]),
        ),
    ]
}

fn writers() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "a braces constraint reading the writer's unknown, the writer's value and the \
                 sub's own value",
                "Asm",
                format!(
                    "{PLATE_T}structure def Asm {{ param k : Length = 4mm   let u : Length = {{u}}   \
                     sub d : Plate {{ t = 5mm   constraint t + u <= 25mm   constraint u >= self.k }} }}"
                ),
            )
            .unknown("u", "Asm.u", &[Mm(3.0), Mm(4.0), Mm(12.0), Mm(20.0), Mm(21.0)]),
        ),
        Case::stating(
            Design::new(
                "an owner written in braces, its braces constraint reading the owner's writer",
                "Asm",
                "structure def Mid { param u : Length = {u}   constraint u <= 20mm }\n\
                 structure def Asm { param k : Length = 4mm   sub s : Mid { constraint u >= self.k } }",
            )
            .owned_by("Asm.s")
            .unknown("u", "Asm.s.u", &[Mm(3.0), Mm(4.0), Mm(12.0), Mm(20.0), Mm(21.0)]),
        ),
    ]
}

fn elements() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "elements and the count of a collection the part cannot affect",
                "Asm",
                format!(
                    "{VENT}structure def Asm {{ let u : Length = {{u}}   sub vents : List<Vent>   \
                     constraint vents.count == 3   constraint u + vents[2].w <= 12mm   \
                     constraint u >= vents[0].w * 2   constraint 2 < vents.count and u <= 11mm }}"
                ),
            )
            .unknown(
                "u",
                "Asm.u",
                &[Mm(3.0), Mm(4.0), Mm(7.0), Mm(10.0), Mm(11.0)],
            ),
        ),
        Case::stating(
            Design::new(
                "an element past the end of a fixed count",
                "Asm",
                format!(
                    "{VENT}structure def Asm {{ let u : Length = {{u}}   sub vents : List<Vent>   \
                     constraint vents.count == 3   constraint u >= 1mm   \
                     constraint u + vents[3].w <= 12mm }}"
                ),
            )
            .unknown("u", "Asm.u", &[Mm(0.5), Mm(1.0), Mm(5.0)]),
        ),
        Case::stating(
            Design::new(
                "two keyed entries read by key",
                "M",
                "structure def Vent { param w : Length = 1mm }\n\
                 structure def M { let u : Length = {u}   \
                 sub vents : Keyed<Vent> { \"a\" => { w = 3mm }   \"b\" => { w = 5mm } }   \
                 constraint u + vents[\"a\"].w <= 10mm   constraint u >= vents[\"b\"].w }",
            )
            .unknown("u", "M.u", &[Mm(4.0), Mm(5.0), Mm(6.0), Mm(7.0), Mm(8.0)]),
        ),
        // The counting enters only single subs, so an entry the part
        // reaches stays unentered.
        Case::stating(
            Design::new(
                "a keyed entry given an expression of the unknown in braces, read by key",
                "M",
                "structure def Vent { param w : Length = 1mm }\n\
                 structure def M { let u : Length = {u}   \
                 sub vents : Keyed<Vent> { \"a\" => { w = u * 2 }   \"b\" => { w = 5mm } }   \
                 constraint vents[\"a\"].w <= 16mm   constraint u >= vents[\"b\"].w }",
            )
            .unknown("u", "M.u", &[Mm(4.0), Mm(5.0), Mm(6.0), Mm(8.0), Mm(9.0)]),
        )
        .unentered(&["u"], "M.vents[\"a\"]"),
        Case::stating(
            Design::new(
                "a keyed entry given the unknown in braces, read by key",
                "M",
                "structure def Vent { param w : Length = 1mm }\n\
                 structure def M { \
                 sub vents : Keyed<Vent> { \"a\" => { w = {u} }   \"b\" => { w = 5mm } }   \
                 constraint vents[\"a\"].w <= 10mm   constraint vents[\"a\"].w >= vents[\"b\"].w }",
            )
            .unknown(
                "u",
                "M/auto[vents[\"a\"].w]",
                &[Mm(4.0), Mm(5.0), Mm(7.0), Mm(10.0), Mm(11.0)],
            ),
        )
        .unentered(&["u"], "M.vents[\"a\"]"),
    ]
}

fn members_lets_and_functions() -> Vec<Case> {
    vec![
        Case::stating(
            Design::new(
                "a member two levels down, each level a braces formula",
                "Asm",
                format!(
                    "{PLATE_T}structure def Mid {{ param x : Length   sub p : Plate {{ t = x * 2 }} }}\n\
                     structure def Asm {{ let u : Length = {{u}}   sub m : Mid {{ x = u }}   \
                     constraint self.m.p.t >= 10mm }}"
                ),
            )
            .unknown("u", "Asm.u", &[Mm(4.0), Mm(5.0), Mm(10.0), Mm(15.0), Mm(16.0)]),
        ),
        Case::stating(
            Design::new(
                "an auto argument passed on two levels, over a default",
                "Asm",
                "structure def Beam { param len : Length = 50mm   constraint len >= 10mm   \
                 constraint len <= 100mm }\n\
                 structure def Mid { param a_len : Length = 40mm   sub a : Beam { len = a_len } }\n\
                 structure def Asm { sub m : Mid { a_len = {u} }   constraint self.m.a.len <= 60mm }",
            )
            .unknown("u", "Asm/auto[m.a_len]", &[Mm(5.0), Mm(10.0), Mm(30.0), Mm(60.0), Mm(70.0)]),
        ),
        Case::stating(
            Design::new(
                "a let holding a whole comparison",
                "Asm",
                "structure def Asm { let u : Length = {u}   let ok = u <= 7mm   \
                 constraint ok and u >= 2mm }",
            )
            .unknown("u", "Asm.u", &[Mm(1.0), Mm(2.0), Mm(5.0), Mm(7.0), Mm(8.0)]),
        ),
        Case::stating(
            Design::new(
                "two lets, each a comparison side, one in another unit",
                "Asm",
                "structure def Asm { let u : Length = {u}   let lo = u * 3   let hi = lo + 1cm   \
                 constraint hi <= 40mm   constraint lo >= 6mm }",
            )
            .unknown("u", "Asm.u", &[Mm(1.0), Mm(2.0), Mm(6.0), Mm(10.0), Mm(11.0)]),
        ),
        Case::stating(
            Design::new(
                "a named function of the unknown, calling another named function",
                "Asm",
                "fn half(x : Length) -> Length { x / 2 }\n\
                 fn twice(x : Length) -> Length { half(x) * 4 }\n\
                 structure def Asm { let u : Length = {u}   constraint u >= 2mm   \
                 constraint twice(u) <= 30mm }",
            )
            .unknown("u", "Asm.u", &[Mm(1.0), Mm(2.0), Mm(10.0), Mm(15.0), Mm(16.0)]),
        ),
        Case::stating(
            Design::new(
                "a named function with a let in its body, of the unknown and a value",
                "Asm",
                "fn span(a : Length, b : Length) -> Length { let s = a + b; s * 2 }\n\
                 structure def Asm { param k : Length = 3mm   let u : Length = {u}   \
                 constraint u >= 1mm   constraint span(u, self.k) <= 20mm }",
            )
            .unknown("u", "Asm.u", &[Mm(0.5), Mm(1.0), Mm(4.0), Mm(7.0), Mm(8.0)]),
        ),
    ]
}
