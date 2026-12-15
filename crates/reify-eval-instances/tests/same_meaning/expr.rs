//! A small expression of the language, as the laws about expressions
//! enumerate, rewrite and print it.

use std::fmt;

/// The name a quantifier binds.
pub const BOUND: &str = "i";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Mul,
    Sub,
    Equal,
    Less,
    And,
    Or,
}

impl Op {
    pub const ALL: [Op; 7] = [
        Op::Add,
        Op::Mul,
        Op::Sub,
        Op::Equal,
        Op::Less,
        Op::And,
        Op::Or,
    ];

    fn text(self) -> &'static str {
        match self {
            Op::Add => "+",
            Op::Mul => "*",
            Op::Sub => "-",
            Op::Equal => "==",
            Op::Less => "<",
            Op::And => "and",
            Op::Or => "or",
        }
    }

    /// Whether the catalogue's entry I7 says the operands may change places.
    pub fn commutes(self) -> bool {
        !matches!(self, Op::Sub | Op::Less)
    }

    /// The type of each operand.
    pub fn takes(self) -> Type {
        match self {
            Op::Add | Op::Mul | Op::Sub | Op::Equal | Op::Less => Type::Int,
            Op::And | Op::Or => Type::Bool,
        }
    }

    pub fn gives(self) -> Type {
        match self {
            Op::Add | Op::Mul | Op::Sub => Type::Int,
            Op::Equal | Op::Less | Op::And | Op::Or => Type::Bool,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantifier {
    Forall,
    Exists,
}

impl Quantifier {
    fn text(self) -> &'static str {
        match self {
            Quantifier::Forall => "forall",
            Quantifier::Exists => "exists",
        }
    }

    /// The operator that joins the quantifier's unrolled form.
    fn joins(self) -> Op {
        match self {
            Quantifier::Forall => Op::And,
            Quantifier::Exists => Op::Or,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// A name or a literal, as its source text.
    Atom(String),
    Binary(Op, Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    /// A condition and its two arms.
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    /// A quantifier over a literal list, and its body, which reads the
    /// element as [`BOUND`].
    Quantified(Quantifier, Vec<Expr>, Box<Expr>),
    /// A call of the named function.
    Call(String, Vec<Expr>),
}

impl Expr {
    pub fn atom(text: &str) -> Expr {
        Expr::Atom(text.to_owned())
    }

    pub fn binary(op: Op, left: Expr, right: Expr) -> Expr {
        Expr::Binary(op, Box::new(left), Box::new(right))
    }

    pub fn not(operand: Expr) -> Expr {
        Expr::Not(Box::new(operand))
    }

    pub fn if_then_else(condition: Expr, then: Expr, otherwise: Expr) -> Expr {
        Expr::If(Box::new(condition), Box::new(then), Box::new(otherwise))
    }

    pub fn quantified(quantifier: Quantifier, elements: Vec<Expr>, body: Expr) -> Expr {
        Expr::Quantified(quantifier, elements, Box::new(body))
    }

    /// The expression with every read of the name `name` replaced by
    /// `with`. A quantifier's body is left as it is where `name` is the name
    /// the quantifier binds.
    pub fn substituted(&self, name: &str, with: &Expr) -> Expr {
        let on = |part: &Expr| part.substituted(name, with);
        match self {
            Expr::Atom(text) if text == name => with.clone(),
            Expr::Atom(_) => self.clone(),
            Expr::Binary(op, left, right) => Expr::binary(*op, on(left), on(right)),
            Expr::Not(operand) => Expr::not(on(operand)),
            Expr::If(condition, then, otherwise) => {
                Expr::if_then_else(on(condition), on(then), on(otherwise))
            }
            Expr::Quantified(quantifier, elements, body) => {
                let body = if name == BOUND {
                    body.as_ref().clone()
                } else {
                    on(body)
                };
                Expr::quantified(*quantifier, elements.iter().map(on).collect(), body)
            }
            Expr::Call(function, arguments) => {
                Expr::Call(function.clone(), arguments.iter().map(on).collect())
            }
        }
    }

    /// Each place of the expression `rewrite` rewrites, the expression's own
    /// included: the part that was there, and the whole expression with the
    /// rewritten part in its place. With `outside_arms`, the places inside an
    /// arm of an `if` or the body of a quantifier are left alone.
    fn rewritten_once(
        &self,
        outside_arms: bool,
        rewrite: &dyn Fn(&Expr) -> Option<Expr>,
    ) -> Vec<(Expr, Expr)> {
        let mut rewritten: Vec<(Expr, Expr)> = rewrite(self)
            .map(|whole| (self.clone(), whole))
            .into_iter()
            .collect();
        let mut within = |part: &Expr, rebuild: &dyn Fn(Expr) -> Expr| {
            let inside = part.rewritten_once(outside_arms, rewrite);
            rewritten.extend(inside.into_iter().map(|(was, new)| (was, rebuild(new))));
        };
        match self {
            Expr::Atom(_) => {}
            Expr::Binary(op, left, right) => {
                within(left, &|new| Expr::binary(*op, new, right.as_ref().clone()));
                within(right, &|new| Expr::binary(*op, left.as_ref().clone(), new));
            }
            Expr::Not(operand) => within(operand, &Expr::not),
            Expr::If(condition, then, otherwise) => {
                let (condition, then, otherwise) = (&**condition, &**then, &**otherwise);
                within(condition, &|new| {
                    Expr::if_then_else(new, then.clone(), otherwise.clone())
                });
                if !outside_arms {
                    within(then, &|new| {
                        Expr::if_then_else(condition.clone(), new, otherwise.clone())
                    });
                    within(otherwise, &|new| {
                        Expr::if_then_else(condition.clone(), then.clone(), new)
                    });
                }
            }
            Expr::Quantified(quantifier, elements, body) => {
                for (at, element) in elements.iter().enumerate() {
                    within(element, &|new| {
                        let mut elements = elements.clone();
                        elements[at] = new;
                        Expr::quantified(*quantifier, elements, body.as_ref().clone())
                    });
                }
                if !outside_arms {
                    within(body, &|new| {
                        Expr::quantified(*quantifier, elements.clone(), new)
                    });
                }
            }
            Expr::Call(function, arguments) => {
                for (at, argument) in arguments.iter().enumerate() {
                    within(argument, &|new| {
                        let mut arguments = arguments.clone();
                        arguments[at] = new;
                        Expr::Call(function.clone(), arguments)
                    });
                }
            }
        }
        rewritten
    }

    /// The expression with the operands of one operator that commutes
    /// changed places, or the list of one quantifier reversed: once for
    /// each place where that changes the text.
    pub fn with_operands_swapped(&self) -> Vec<Expr> {
        let swapped = |part: &Expr| match part {
            Expr::Binary(op, left, right) if op.commutes() && left != right => {
                Some(Expr::Binary(*op, right.clone(), left.clone()))
            }
            Expr::Quantified(quantifier, elements, body) => {
                let reversed: Vec<Expr> = elements.iter().rev().cloned().collect();
                (reversed != *elements)
                    .then(|| Expr::Quantified(*quantifier, reversed, body.clone()))
            }
            _ => None,
        };
        self.rewritten_once(false, &swapped)
            .into_iter()
            .map(|(_, whole)| whole)
            .collect()
    }

    /// Each subexpression that lies outside every arm of an `if` and every
    /// quantifier's body, the expression itself included, with the
    /// expression that reads `name` in its place.
    pub fn extractions(&self, name: &str) -> Vec<(Expr, Expr)> {
        self.rewritten_once(true, &|_| Some(Expr::atom(name)))
    }

    /// The expression with every quantifier outside a quantifier's body
    /// written out: its body once for each element of its list, joined by
    /// `and` for `forall` and by `or` for `exists`. None where it holds no
    /// quantifier.
    pub fn unrolled(&self) -> Option<Expr> {
        let unrolled = self.with_quantifiers_unrolled();
        (unrolled != *self).then_some(unrolled)
    }

    fn with_quantifiers_unrolled(&self) -> Expr {
        let on = |part: &Expr| part.with_quantifiers_unrolled();
        match self {
            Expr::Atom(_) => self.clone(),
            Expr::Binary(op, left, right) => Expr::binary(*op, on(left), on(right)),
            Expr::Not(operand) => Expr::not(on(operand)),
            Expr::If(condition, then, otherwise) => {
                Expr::if_then_else(on(condition), on(then), on(otherwise))
            }
            Expr::Quantified(quantifier, elements, body) => elements
                .iter()
                .map(|element| body.substituted(BOUND, &on(element)))
                .reduce(|joined, next| Expr::binary(quantifier.joins(), joined, next))
                .expect("a quantifier's list holds an element"),
            Expr::Call(function, arguments) => {
                Expr::Call(function.clone(), arguments.iter().map(on).collect())
            }
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Atom(text) => f.write_str(text),
            Expr::Binary(op, left, right) => write!(f, "({left} {} {right})", op.text()),
            Expr::Not(operand) => write!(f, "(not {operand})"),
            Expr::If(condition, then, otherwise) => {
                write!(f, "(if {condition} then {then} else {otherwise})")
            }
            Expr::Quantified(quantifier, elements, body) => {
                write!(
                    f,
                    "({} {BOUND} in [{}]: {body})",
                    quantifier.text(),
                    listed(elements)
                )
            }
            Expr::Call(function, arguments) => write!(f, "{function}({})", listed(arguments)),
        }
    }
}

fn listed(expressions: &[Expr]) -> String {
    let texts: Vec<String> = expressions.iter().map(ToString::to_string).collect();
    texts.join(", ")
}

/// Every expression of type `of` that is one operator over atoms: each
/// operator giving `of`, over every pair of `ints` or of `bools` as its
/// operands take.
pub fn over_atoms(of: Type, ints: &[&str], bools: &[&str]) -> Vec<Expr> {
    let mut expressions = Vec::new();
    for op in Op::ALL.into_iter().filter(|op| op.gives() == of) {
        let atoms = match op.takes() {
            Type::Int => ints,
            Type::Bool => bools,
        };
        for left in atoms {
            for right in atoms {
                expressions.push(Expr::binary(op, Expr::atom(left), Expr::atom(right)));
            }
        }
    }
    expressions
}

#[cfg(test)]
mod tests {
    use super::{BOUND, Expr, Op, Quantifier};

    fn sum(left: &str, right: &str) -> Expr {
        Expr::binary(Op::Add, Expr::atom(left), Expr::atom(right))
    }

    #[test]
    fn operands_change_places_one_operator_at_a_time() {
        let nested = Expr::binary(Op::Sub, sum("a", "b"), sum("u", "u"));
        let swapped: Vec<String> = nested
            .with_operands_swapped()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(swapped, ["((b + a) - (u + u))"]);
    }

    #[test]
    fn a_subexpression_inside_an_arm_or_a_body_is_not_extracted() {
        let guarded = Expr::if_then_else(Expr::atom("on"), sum("a", "b"), Expr::atom("u"));
        let extracted: Vec<String> = guarded
            .extractions("t")
            .iter()
            .map(|(part, rest)| format!("{part} out of {rest}"))
            .collect();
        assert_eq!(
            extracted,
            [
                "(if on then (a + b) else u) out of t",
                "on out of (if t then (a + b) else u)"
            ]
        );
    }

    #[test]
    fn a_quantifier_is_written_out_element_by_element() {
        let positive = Expr::binary(Op::Less, Expr::atom("0"), Expr::atom(BOUND));
        let all = Expr::quantified(
            Quantifier::Forall,
            vec![Expr::atom("a"), sum("a", "b")],
            positive,
        );
        assert_eq!(
            all.unrolled().map(|unrolled| unrolled.to_string()),
            Some("((0 < a) and (0 < (a + b)))".to_owned())
        );
        assert_eq!(sum("a", "b").unrolled(), None);
    }
}
