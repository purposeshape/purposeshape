//! The kernel-neutral product structure of an imported CAD assembly (STEP via
//! OCCT XDE today; `docs/prds/v0_6/step-assembly-import.md` §5 C1).
//!
//! Products are addressed by name plus a 1-based dedupe index assigned in reader
//! traversal order, never by a kernel label. A [`Placement`] maps product-local
//! coordinates into the PARENT product's frame,
//! `p_parent = rotation · p_local + translation`, in metres with a row-major
//! rotation carried exactly as read: not orthonormalised and possibly improper.
//! Validating it is the generator's job (C2.4).
//!
//! [`ProductRef::address`] is the one spelling of a product reference inside
//! generated Reify text (the product argument of `step_solid`/`step_body`),
//! and [`ProductRef::from_address`] is its one decoder.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;

use crate::ri_literal::string_literal_carries;

/// Name + 1-based dedupe index: the stable address of one product.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProductRef {
    pub name: String,
    pub dedupe_index: u32,
}

impl fmt::Display for ProductRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.name, self.dedupe_index)
    }
}

impl ProductRef {
    /// The name with every character a plain Reify string literal cannot
    /// carry ([`crate::string_literal_carries`]), plus `#` and `%`, written as
    /// its UTF-8 bytes `%XX` (uppercase hex), then `#<dedupe>`:
    /// `CornerCasting#1`, `Bolt %22M8%22#1`, and the C1 control U+0096 as
    /// `Bracket%C2%96A#1`. Every other character, non-ASCII included, is
    /// kept verbatim: `Gehäuse#1`.
    pub fn address(&self) -> String {
        let mut address = String::with_capacity(self.name.len() + 4);
        for character in self.name.chars() {
            if is_address_escaped(character) {
                for byte in character.encode_utf8(&mut [0; 4]).bytes() {
                    address.push_str(&format!("%{byte:02X}"));
                }
            } else {
                address.push(character);
            }
        }
        address.push_str(&format!("#{}", self.dedupe_index));
        address
    }

    /// The inverse of [`Self::address`]. Splits at the last `#`; a bare name
    /// (no `#`) addresses dedupe 1.
    // G-allow: decoded by β #8055 (ProductRef::from_address)
    pub fn from_address(address: &str) -> Result<ProductRef, ProductAddressError> {
        let fault = |kind| ProductAddressError {
            address: address.to_string(),
            kind,
        };
        let (encoded_name, dedupe_index) = match address.rsplit_once('#') {
            None => (address, 1),
            Some((encoded_name, dedupe)) => {
                let dedupe_index = parse_decimal(dedupe)
                    .ok_or_else(|| fault(ProductAddressFault::InvalidDedupe))?;
                if dedupe_index == 0 {
                    return Err(fault(ProductAddressFault::ZeroDedupe));
                }
                (encoded_name, dedupe_index)
            }
        };
        let name = percent_decode(encoded_name).map_err(fault)?;
        Ok(ProductRef { name, dedupe_index })
    }
}

fn is_address_escaped(character: char) -> bool {
    matches!(character, '#' | '%') || !string_literal_carries(character)
}

fn parse_decimal(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn percent_decode(text: &str) -> Result<String, ProductAddressFault> {
    let hex_digit = |byte: u8| char::from(byte).to_digit(16);
    let mut decoded = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            decoded.push(byte);
            continue;
        }
        let high = bytes.next().and_then(hex_digit);
        let low = bytes.next().and_then(hex_digit);
        let (high, low) = high.zip(low).ok_or(ProductAddressFault::MalformedEscape)?;
        decoded.push((high << 4 | low) as u8);
    }
    String::from_utf8(decoded).map_err(|_| ProductAddressFault::InvalidUtf8)
}

/// An address [`ProductRef::from_address`] cannot decode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProductAddressError {
    pub address: String,
    pub kind: ProductAddressFault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductAddressFault {
    ZeroDedupe,
    InvalidDedupe,
    MalformedEscape,
    InvalidUtf8,
}

impl fmt::Display for ProductAddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            ProductAddressFault::ZeroDedupe => "dedupe index 0 (indices are 1-based)",
            ProductAddressFault::InvalidDedupe => {
                "the text after the last `#` is not a dedupe index"
            }
            ProductAddressFault::MalformedEscape => "a `%` is not followed by two hex digits",
            ProductAddressFault::InvalidUtf8 => "the decoded name is not UTF-8",
        };
        write!(f, "product address {:?}: {reason}", self.address)
    }
}

impl std::error::Error for ProductAddressError {}

/// A component's pose in its parent product's frame (metres, row-major rotation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub translation: [f64; 3],
    pub rotation: [[f64; 3]; 3],
}

impl Placement {
    pub const IDENTITY: Placement = Placement {
        translation: [0.0; 3],
        rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };
}

/// One occurrence of `product` inside an assembly.
#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub product: ProductRef,
    pub instance_name: String,
    pub location: Placement,
}

/// An assembly places components and owns no bodies; a part is the reverse.
#[derive(Clone, Debug, PartialEq)]
pub enum ProductKind {
    Assembly { components: Vec<Component> },
    Part { solid_count: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProductNode {
    pub product: ProductRef,
    pub kind: ProductKind,
}

impl ProductNode {
    /// The occurrences this product places: none for a [`ProductKind::Part`].
    pub fn components(&self) -> &[Component] {
        match &self.kind {
            ProductKind::Assembly { components } => components,
            ProductKind::Part { .. } => &[],
        }
    }
}

/// A validated product DAG: every reference resolves, refs are unique and
/// 1-based, and no product contains itself.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductTree {
    products: Vec<ProductNode>,
    roots: Vec<ProductRef>,
    positions: HashMap<ProductRef, usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProductTreeError {
    NoRoots,
    ZeroDedupeIndex(ProductRef),
    DuplicateProduct(ProductRef),
    DanglingComponent {
        parent: ProductRef,
        target: ProductRef,
    },
    DanglingRoot(ProductRef),
    Cycle(ProductRef),
}

impl fmt::Display for ProductTreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRoots => write!(f, "product tree has no root product"),
            Self::ZeroDedupeIndex(product) => {
                write!(
                    f,
                    "product {product} has dedupe index 0 (indices are 1-based)"
                )
            }
            Self::DuplicateProduct(product) => write!(f, "product {product} appears twice"),
            Self::DanglingComponent { parent, target } => write!(
                f,
                "assembly {parent} has a component referencing absent product {target}"
            ),
            Self::DanglingRoot(product) => write!(f, "root {product} is not a product of the tree"),
            Self::Cycle(product) => write!(f, "product {product} contains itself"),
        }
    }
}

impl std::error::Error for ProductTreeError {}

impl ProductTree {
    /// Validates and builds a tree, returning the first violated invariant.
    pub fn new(
        products: Vec<ProductNode>,
        roots: Vec<ProductRef>,
    ) -> Result<ProductTree, ProductTreeError> {
        if roots.is_empty() {
            return Err(ProductTreeError::NoRoots);
        }
        let mut positions = HashMap::with_capacity(products.len());
        for (index, node) in products.iter().enumerate() {
            if node.product.dedupe_index == 0 {
                return Err(ProductTreeError::ZeroDedupeIndex(node.product.clone()));
            }
            match positions.entry(node.product.clone()) {
                Entry::Occupied(_) => {
                    return Err(ProductTreeError::DuplicateProduct(node.product.clone()));
                }
                Entry::Vacant(slot) => {
                    slot.insert(index);
                }
            }
        }
        let tree = ProductTree {
            products,
            roots,
            positions,
        };
        for node in &tree.products {
            if let Some(component) = node
                .components()
                .iter()
                .find(|component| tree.position(&component.product).is_none())
            {
                return Err(ProductTreeError::DanglingComponent {
                    parent: node.product.clone(),
                    target: component.product.clone(),
                });
            }
        }
        if let Some(root) = tree.roots.iter().find(|root| tree.position(root).is_none()) {
            return Err(ProductTreeError::DanglingRoot(root.clone()));
        }
        tree.check_acyclic()?;
        Ok(tree)
    }

    pub fn products(&self) -> &[ProductNode] {
        &self.products
    }

    pub fn roots(&self) -> &[ProductRef] {
        &self.roots
    }

    pub fn product(&self, product: &ProductRef) -> Option<&ProductNode> {
        self.position(product).map(|index| &self.products[index])
    }

    /// Index of `product` in [`Self::products`].
    pub fn position(&self, product: &ProductRef) -> Option<usize> {
        self.positions.get(product).copied()
    }

    /// Iterative white/grey/black DFS over the component graph from every
    /// product; a component reaching a grey product closes a cycle.
    /// Precondition: every component target resolves.
    fn check_acyclic(&self) -> Result<(), ProductTreeError> {
        #[derive(Clone, Copy, PartialEq)]
        enum Colour {
            White,
            Grey,
            Black,
        }
        let target_index = |component: &Component| {
            self.position(&component.product)
                .expect("component targets were resolved before the cycle check")
        };
        let mut colour = vec![Colour::White; self.products.len()];
        for start in 0..self.products.len() {
            if colour[start] != Colour::White {
                continue;
            }
            colour[start] = Colour::Grey;
            let mut stack = vec![(start, 0usize)];
            while let Some(frame) = stack.last_mut() {
                let (node, next_component) = *frame;
                match self.products[node].components().get(next_component) {
                    Some(component) => {
                        frame.1 += 1;
                        let target = target_index(component);
                        match colour[target] {
                            Colour::Grey => {
                                return Err(ProductTreeError::Cycle(component.product.clone()));
                            }
                            Colour::White => {
                                colour[target] = Colour::Grey;
                                stack.push((target, 0));
                            }
                            Colour::Black => {}
                        }
                    }
                    None => {
                        colour[node] = Colour::Black;
                        stack.pop();
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pref(name: &str, dedupe_index: u32) -> ProductRef {
        ProductRef {
            name: name.to_string(),
            dedupe_index,
        }
    }

    fn part(name: &str, dedupe_index: u32, solid_count: u32) -> ProductNode {
        ProductNode {
            product: pref(name, dedupe_index),
            kind: ProductKind::Part { solid_count },
        }
    }

    fn assembly(name: &str, dedupe_index: u32, components: Vec<Component>) -> ProductNode {
        ProductNode {
            product: pref(name, dedupe_index),
            kind: ProductKind::Assembly { components },
        }
    }

    fn comp(target: ProductRef, instance_name: &str, x: f64) -> Component {
        Component {
            product: target,
            instance_name: instance_name.to_string(),
            location: Placement {
                translation: [x, 0.0, 0.0],
                ..Placement::IDENTITY
            },
        }
    }

    fn container_tree_products() -> Vec<ProductNode> {
        vec![
            assembly(
                "Container",
                1,
                vec![
                    comp(pref("Casting", 1), "Casting-1", 0.0),
                    comp(pref("Casting", 1), "Casting-2", 1.0),
                    comp(pref("Wall", 1), "Wall-1", 0.0),
                ],
            ),
            part("Casting", 1, 1),
            assembly("Wall", 1, vec![comp(pref("Panel", 1), "Panel-1", 0.0)]),
            part("Panel", 1, 3),
        ]
    }

    #[test]
    fn valid_tree_constructs_and_resolves_refs() {
        let products = container_tree_products();
        let tree = ProductTree::new(products.clone(), vec![pref("Container", 1)])
            .expect("a well-formed tree constructs");

        assert_eq!(tree.roots(), &[pref("Container", 1)]);
        assert_eq!(tree.products(), products.as_slice());

        let casting = tree
            .product(&pref("Casting", 1))
            .expect("shared part is present");
        assert_eq!(casting.kind, ProductKind::Part { solid_count: 1 });
        assert!(casting.components().is_empty());

        let container = tree
            .product(&pref("Container", 1))
            .expect("root is present");
        let components = container.components();
        assert_eq!(components.len(), 3);
        assert_eq!(components[0].product, pref("Casting", 1));
        assert_eq!(components[1].product, pref("Casting", 1));
        assert_eq!(components[1].location.translation, [1.0, 0.0, 0.0]);

        for (index, node) in tree.products().iter().enumerate() {
            assert_eq!(tree.position(&node.product), Some(index));
        }
        assert_eq!(tree.position(&pref("Ghost", 1)), None);
        assert_eq!(tree.position(&pref("Casting", 2)), None);
        assert!(tree.product(&pref("Ghost", 1)).is_none());
    }

    #[test]
    fn same_name_with_distinct_dedupe_indices_are_distinct_products() {
        let tree = ProductTree::new(
            vec![
                assembly(
                    "Frame",
                    1,
                    vec![
                        comp(pref("Pin", 1), "Pin-1", 0.0),
                        comp(pref("Pin", 2), "Pin-2", 0.3),
                    ],
                ),
                part("Pin", 1, 1),
                part("Pin", 2, 1),
            ],
            vec![pref("Frame", 1)],
        )
        .expect("two products sharing a name but not a dedupe index are accepted");

        assert_eq!(tree.position(&pref("Pin", 1)), Some(1));
        assert_eq!(tree.position(&pref("Pin", 2)), Some(2));
    }

    #[test]
    fn product_ref_display_is_name_hash_dedupe_index() {
        assert_eq!(pref("Pin", 2).to_string(), "Pin#2");
    }

    #[test]
    fn each_violated_invariant_is_rejected_with_its_own_error() {
        let cases: Vec<(&str, Vec<ProductNode>, Vec<ProductRef>, ProductTreeError)> = vec![
            (
                "no roots",
                vec![part("Solo", 1, 1)],
                vec![],
                ProductTreeError::NoRoots,
            ),
            (
                "zero dedupe index",
                vec![part("Solo", 0, 1)],
                vec![pref("Solo", 0)],
                ProductTreeError::ZeroDedupeIndex(pref("Solo", 0)),
            ),
            (
                "duplicate product",
                vec![
                    assembly("Top", 1, vec![comp(pref("Pin", 1), "Pin-1", 0.0)]),
                    part("Pin", 1, 1),
                    part("Pin", 1, 2),
                ],
                vec![pref("Top", 1)],
                ProductTreeError::DuplicateProduct(pref("Pin", 1)),
            ),
            (
                "dangling component",
                vec![assembly(
                    "Top",
                    1,
                    vec![comp(pref("Ghost", 1), "Ghost-1", 0.0)],
                )],
                vec![pref("Top", 1)],
                ProductTreeError::DanglingComponent {
                    parent: pref("Top", 1),
                    target: pref("Ghost", 1),
                },
            ),
            (
                "dangling root",
                vec![part("Solo", 1, 1)],
                vec![pref("Solo", 1), pref("Ghost", 1)],
                ProductTreeError::DanglingRoot(pref("Ghost", 1)),
            ),
            (
                "cycle",
                vec![
                    assembly("A", 1, vec![comp(pref("B", 1), "B-1", 0.0)]),
                    assembly("B", 1, vec![comp(pref("A", 1), "A-1", 0.0)]),
                ],
                vec![pref("A", 1)],
                ProductTreeError::Cycle(pref("A", 1)),
            ),
        ];

        for (label, products, roots, expected) in cases {
            match ProductTree::new(products, roots) {
                Ok(_) => panic!("{label}: expected {expected:?}, but the tree was accepted"),
                Err(actual) => assert_eq!(actual, expected, "{label}"),
            }
        }
    }

    #[test]
    fn errors_name_the_offending_product_ref() {
        let error = ProductTreeError::DanglingComponent {
            parent: pref("Top", 1),
            target: pref("Ghost", 3),
        };
        let message = error.to_string();
        assert!(message.contains("Top#1"), "{message}");
        assert!(message.contains("Ghost#3"), "{message}");
        assert!(
            ProductTreeError::Cycle(pref("A", 2))
                .to_string()
                .contains("A#2")
        );
    }

    fn address_cases() -> Vec<(ProductRef, &'static str)> {
        vec![
            (pref("CornerCasting", 1), "CornerCasting#1"),
            (pref("Pin", 2), "Pin#2"),
            (pref("Bolt \"M8\"", 1), "Bolt %22M8%22#1"),
            (pref("a#b", 3), "a%23b#3"),
            (pref("50%", 1), "50%25#1"),
            (pref("{x}\\", 1), "%7Bx%7D%5C#1"),
            (pref("tab\there", 1), "tab%09here#1"),
            (pref("del\u{7f}", 1), "del%7F#1"),
            (pref("Gehäuse", 1), "Gehäuse#1"),
            (pref("", 1), "#1"),
            (pref("Bracket\u{96}A", 1), "Bracket%C2%96A#1"),
            (pref("nel\u{85}", 1), "nel%C2%85#1"),
            (pref("\u{9f}", 1), "%C2%9F#1"),
        ]
    }

    #[test]
    fn address_percent_encodes_only_literal_breaking_bytes_then_appends_the_dedupe() {
        for (product, expected) in address_cases() {
            assert_eq!(product.address(), expected, "{product:?}");
        }
    }

    #[test]
    fn from_address_inverts_address() {
        for (product, address) in address_cases() {
            assert_eq!(
                ProductRef::from_address(address),
                Ok(product),
                "{address:?}"
            );
        }
    }

    #[test]
    fn every_address_is_carried_by_a_string_literal_and_decodes_back() {
        let characters = (0..=0xFFFF)
            .filter_map(char::from_u32)
            .chain(['\u{10000}', '\u{10FFFF}']);
        for character in characters {
            let code_point = u32::from(character);
            let product = pref(&format!("a{character}b"), 2);
            let address = product.address();
            assert_eq!(
                crate::first_unrepresentable_char(&address),
                None,
                "{character:?} (U+{code_point:04X}): address {address:?} is not a string literal"
            );
            assert_eq!(
                ProductRef::from_address(&address),
                Ok(product),
                "{character:?} (U+{code_point:04X}): address {address:?} does not decode back"
            );
        }
    }

    #[test]
    fn a_bare_name_addresses_dedupe_1() {
        assert_eq!(
            ProductRef::from_address("CornerCasting"),
            Ok(pref("CornerCasting", 1))
        );
    }

    #[test]
    fn malformed_addresses_are_rejected_with_typed_errors() {
        let cases = [
            ("Pin#0", ProductAddressFault::ZeroDedupe),
            ("Pin#x", ProductAddressFault::InvalidDedupe),
            ("Pin#", ProductAddressFault::InvalidDedupe),
            ("50%2#1", ProductAddressFault::MalformedEscape),
            ("50%#1", ProductAddressFault::MalformedEscape),
            ("50%zz#1", ProductAddressFault::MalformedEscape),
            ("%FF#1", ProductAddressFault::InvalidUtf8),
        ];
        for (address, kind) in cases {
            let error = ProductRef::from_address(address)
                .expect_err(&format!("{address:?} must be rejected"));
            assert_eq!(error.kind, kind, "{address:?}");
            assert_eq!(error.address, address);
            assert!(error.to_string().contains(address), "{error}");
        }
    }
}
