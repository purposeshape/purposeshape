//! The one text form of an [`InstancePath`], both ways: `Display` prints a
//! path and `FromStr` parses back exactly the text `Display` prints, so the
//! two invert each other. The grammar is rule F of
//! docs/instance-kinds-design.md.

use std::fmt::{self, Write as _};
use std::str::FromStr;

use crate::instance_path::{
    AutoAnchor, AutoSite, AutoSiteSegment, CallChain, ChainLink, DefinitionName, ElementKey,
    InstancePath, InstancePathError, ModuleName, PathElement, PathKey, PathName, PathStep,
    is_name_char,
};

const MODULE_SEPARATOR: &str = "::";

/// The brackets and separator of a specialisation's type arguments,
/// `Name<Arg,Arg>`.
const TYPE_ARGUMENTS_OPEN: char = '<';
const TYPE_ARGUMENT_SEPARATOR: &str = ",";
const TYPE_ARGUMENTS_CLOSE: &str = ">";

/// What opens an element key, in a chain's element link or as a set's
/// member in a path's element: `@` and then the key in exactly
/// [`ELEMENT_KEY_DIGITS`] lowercase hexadecimal digits, leading zeros kept,
/// so each key has one spelling.
const ELEMENT_LINK: &str = "@";
const ELEMENT_KEY_DIGITS: usize = 32;

/// Declares `Word`, so the printer's text of each word and the parser's
/// reading of it come from one row. `connect` is also the anchor word of a
/// connect's unknown, `connect[k]` inside `/auto[...]`: the slash keeps the
/// step apart from the anchor.
macro_rules! words {
    ($($word:ident = $text:literal,)+) => {
        /// The word after a slash that names a fixed child.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum Word {
            $($word,)+
        }

        impl Word {
            fn text(self) -> &'static str {
                match self {
                    $(Word::$word => $text,)+
                }
            }

            fn from_text(text: &str) -> Option<Word> {
                match text {
                    $($text => Some(Word::$word),)+
                    _ => None,
                }
            }
        }
    };
}

words! {
    Summary = "summary",
    AsValue = "as-value",
    Defs = "defs",
    Constraint = "constraint",
    Braces = "braces",
    Purpose = "purpose",
    Arguments = "arguments",
    Guard = "guard",
    Count = "count",
    At = "at",
    Connect = "connect",
    Auto = "auto",
    Made = "made",
    Open = "open",
    Problem = "problem",
    Solves = "solves",
    Brep = "brep",
    Mesh = "mesh",
    Call = "call",
    Tolerance = "tolerance",
    Bodies = "bodies",
    Display = "display",
    ExportSet = "export-set",
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_lowercase() || c == '-'
}

// ── printing ─────────────────────────────────────────────────────────────────

impl fmt::Display for InstancePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_definition(f, self.root())?;
        self.steps().iter().try_for_each(|step| write_step(f, step))
    }
}

fn write_definition(f: &mut fmt::Formatter<'_>, definition: &DefinitionName) -> fmt::Result {
    if let Some(module) = definition.module() {
        for (position, segment) in module.segments().iter().enumerate() {
            if position > 0 {
                f.write_char('.')?;
            }
            f.write_str(segment.as_str())?;
        }
        f.write_str(MODULE_SEPARATOR)?;
    }
    f.write_str(definition.name().as_str())?;
    write_type_arguments(f, definition.type_arguments())
}

fn write_type_arguments(f: &mut fmt::Formatter<'_>, arguments: &[DefinitionName]) -> fmt::Result {
    if arguments.is_empty() {
        return Ok(());
    }
    f.write_char(TYPE_ARGUMENTS_OPEN)?;
    for (position, argument) in arguments.iter().enumerate() {
        if position > 0 {
            f.write_str(TYPE_ARGUMENT_SEPARATOR)?;
        }
        write_definition(f, argument)?;
    }
    f.write_str(TYPE_ARGUMENTS_CLOSE)
}

fn write_step(f: &mut fmt::Formatter<'_>, step: &PathStep) -> fmt::Result {
    match step {
        PathStep::Member(name) => write!(f, ".{}", name.as_str()),
        PathStep::Element(element) => write_element(f, element),
        PathStep::Summary => write_word(f, Word::Summary),
        PathStep::AsValue => write_word(f, Word::AsValue),
        PathStep::Defs(definition) => {
            write_word(f, Word::Defs)?;
            write_bracketed(f, |f| write_definition(f, definition))
        }
        PathStep::Constraint(k) => write_numbered(f, Word::Constraint, *k),
        PathStep::Braces => write_word(f, Word::Braces),
        PathStep::Purpose(k) => write_numbered(f, Word::Purpose, *k),
        PathStep::Arguments => write_word(f, Word::Arguments),
        PathStep::Guard(k) => write_numbered(f, Word::Guard, *k),
        PathStep::Count(name) => write_named(f, Word::Count, name),
        PathStep::At(name) => write_named(f, Word::At, name),
        PathStep::Connect(k) => write_numbered(f, Word::Connect, *k),
        PathStep::Auto(site) => {
            write_word(f, Word::Auto)?;
            write_bracketed(f, |f| write_site(f, site))
        }
        PathStep::MadeList => write_word(f, Word::Made),
        PathStep::Made(chain) => write_chained(f, Word::Made, chain),
        PathStep::Open(None) => write_word(f, Word::Open),
        PathStep::Open(Some(chain)) => write_chained(f, Word::Open, chain),
        PathStep::Problem => write_word(f, Word::Problem),
        PathStep::Solves => write_word(f, Word::Solves),
        PathStep::Brep => write_word(f, Word::Brep),
        PathStep::Mesh => write_word(f, Word::Mesh),
        PathStep::Call(chain) => write_chained(f, Word::Call, chain),
        PathStep::Tolerance => write_word(f, Word::Tolerance),
        PathStep::Bodies => write_word(f, Word::Bodies),
        PathStep::Display => write_word(f, Word::Display),
        PathStep::ExportSet => write_word(f, Word::ExportSet),
    }
}

fn write_word(f: &mut fmt::Formatter<'_>, word: Word) -> fmt::Result {
    write!(f, "/{}", word.text())
}

fn write_bracketed(
    f: &mut fmt::Formatter<'_>,
    inner: impl FnOnce(&mut fmt::Formatter<'_>) -> fmt::Result,
) -> fmt::Result {
    f.write_char('[')?;
    inner(f)?;
    f.write_char(']')
}

fn write_numbered(f: &mut fmt::Formatter<'_>, word: Word, k: u64) -> fmt::Result {
    write_word(f, word)?;
    write!(f, "[{k}]")
}

fn write_named(f: &mut fmt::Formatter<'_>, word: Word, name: &PathName) -> fmt::Result {
    write_word(f, word)?;
    write!(f, "[{}]", name.as_str())
}

fn write_chained(f: &mut fmt::Formatter<'_>, word: Word, chain: &CallChain) -> fmt::Result {
    write_word(f, word)?;
    write_bracketed(f, |f| write_chain(f, chain))
}

/// An element's text is what a path prints for it: an index, a quoted key,
/// or a set's member as `@` and its key, in brackets.
impl fmt::Display for PathElement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_element(f, self)
    }
}

fn write_element(f: &mut fmt::Formatter<'_>, element: &PathElement) -> fmt::Result {
    write_bracketed(f, |f| match element {
        PathElement::Index(i) => write!(f, "{i}"),
        PathElement::Key(key) => write_key(f, key),
        PathElement::SetMember(key) => write_element_key(f, *key),
    })
}

fn write_key(f: &mut fmt::Formatter<'_>, key: &PathKey) -> fmt::Result {
    f.write_char('"')?;
    for c in key.as_str().chars() {
        if matches!(c, '"' | '\\') {
            f.write_char('\\')?;
        }
        f.write_char(c)?;
    }
    f.write_char('"')
}

fn write_chain(f: &mut fmt::Formatter<'_>, chain: &CallChain) -> fmt::Result {
    for (position, link) in chain.links().iter().enumerate() {
        if position > 0 {
            f.write_char(',')?;
        }
        match link {
            ChainLink::Number(number) => write!(f, "{number}")?,
            ChainLink::Element(key) => write_element_key(f, *key)?,
        }
    }
    Ok(())
}

/// A set's member, in a chain's element link or as a path's element.
fn write_element_key(f: &mut fmt::Formatter<'_>, key: ElementKey) -> fmt::Result {
    write!(
        f,
        "{ELEMENT_LINK}{:0width$x}",
        key.bits(),
        width = ELEMENT_KEY_DIGITS
    )
}

fn write_site(f: &mut fmt::Formatter<'_>, site: &AutoSite) -> fmt::Result {
    match site.anchor() {
        AutoAnchor::Member { name, key } => {
            f.write_str(name.as_str())?;
            if let Some(key) = key {
                write_bracketed(f, |f| write_key(f, key))?;
            }
        }
        AutoAnchor::Connect(k) => write!(f, "{}[{k}]", Word::Connect.text())?,
    }
    site.segments()
        .iter()
        .try_for_each(|segment| match segment {
            AutoSiteSegment::Argument(name) => write!(f, ".{}", name.as_str()),
            AutoSiteSegment::Chain(chain) => {
                f.write_char('#')?;
                write_chain(f, chain)
            }
            AutoSiteSegment::Placement => write_word(f, Word::At),
        })
}

// ── parsing ──────────────────────────────────────────────────────────────────

impl FromStr for InstancePath {
    type Err = PathTextError;

    fn from_str(text: &str) -> Result<Self, PathTextError> {
        if text.is_empty() {
            return Err(PathTextError::at(0, PathTextProblem::Empty));
        }
        let mut parser = Parser { text, at: 0 };
        let (root, members) = parser.definition_and_members()?;
        let path =
            InstancePath::from_steps(root, members.into_iter().map(PathStep::Member).collect())
                .map_err(|e| PathTextError::at(0, PathTextProblem::Invalid(e)))?;
        parser.steps(path)
    }
}

type Parsed<T> = Result<T, PathTextError>;

struct Parser<'t> {
    text: &'t str,
    at: usize,
}

impl<'t> Parser<'t> {
    fn rest(&self) -> &'t str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn next_char(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, token: &str) -> bool {
        let found = self.rest().starts_with(token);
        if found {
            self.at += token.len();
        }
        found
    }

    fn expect(&mut self, token: &'static str) -> Parsed<()> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(self.problem(PathTextProblem::Expected(token)))
        }
    }

    fn problem(&self, problem: PathTextProblem) -> PathTextError {
        PathTextError::at(self.at, problem)
    }

    /// The longest run of characters from here that `keep` accepts.
    fn run(&mut self, keep: impl Fn(char) -> bool) -> &'t str {
        let rest = self.rest();
        let len = rest.find(|c: char| !keep(c)).unwrap_or(rest.len());
        self.at += len;
        &rest[..len]
    }

    fn bracketed<T>(&mut self, inner: impl FnOnce(&mut Self) -> Parsed<T>) -> Parsed<T> {
        self.expect("[")?;
        let value = inner(self)?;
        self.expect("]")?;
        Ok(value)
    }

    fn name(&mut self) -> Parsed<PathName> {
        let start = self.at;
        let run = self.run(is_name_char);
        if run.is_empty() {
            return Err(PathTextError::at(
                start,
                PathTextProblem::ExpectedIdentifier,
            ));
        }
        PathName::new(run).map_err(|e| PathTextError::at(start, PathTextProblem::Invalid(e)))
    }

    fn number(&mut self) -> Parsed<u64> {
        let start = self.at;
        let digits = self.run(|c| c.is_ascii_digit());
        let refused = |problem| Err(PathTextError::at(start, problem));
        if digits.is_empty() {
            return refused(PathTextProblem::ExpectedNumber);
        }
        if digits.len() > 1 && digits.starts_with('0') {
            return refused(PathTextProblem::NonCanonicalNumber);
        }
        digits
            .parse()
            .or_else(|_| refused(PathTextProblem::NumberOutOfRange))
    }

    fn chain(&mut self) -> Parsed<CallChain> {
        let start = self.at;
        let mut links = vec![self.link()?];
        while self.eat(",") {
            links.push(self.link()?);
        }
        CallChain::of_links(links)
            .map_err(|e| PathTextError::at(start, PathTextProblem::Invalid(e)))
    }

    /// A number, or `@` and an element's key.
    fn link(&mut self) -> Parsed<ChainLink> {
        if self.rest().starts_with(ELEMENT_LINK) {
            return Ok(ChainLink::Element(self.element_key()?));
        }
        Ok(ChainLink::Number(self.number()?))
    }

    /// `@` and exactly [`ELEMENT_KEY_DIGITS`] lowercase hexadecimal digits,
    /// refused at the `@`.
    fn element_key(&mut self) -> Parsed<ElementKey> {
        let start = self.at;
        self.expect(ELEMENT_LINK)?;
        let digits = self.run(|c| c.is_ascii_digit() || matches!(c, 'a'..='f'));
        let refused = || PathTextError::at(start, PathTextProblem::ExpectedElementKey);
        if digits.len() != ELEMENT_KEY_DIGITS {
            return Err(refused());
        }
        let bits = u128::from_str_radix(digits, 16).map_err(|_| refused())?;
        Ok(ElementKey::new(bits))
    }

    fn key(&mut self) -> Parsed<PathKey> {
        let open = self.at;
        self.expect("\"")?;
        let unterminated = || PathTextError::at(open, PathTextProblem::UnterminatedKey);
        let mut key = String::new();
        loop {
            let at = self.at;
            match self.next_char().ok_or_else(unterminated)? {
                '"' => return Ok(PathKey::new(key)),
                '\\' => match self.next_char().ok_or_else(unterminated)? {
                    escaped @ ('"' | '\\') => key.push(escaped),
                    other => {
                        return Err(PathTextError::at(at, PathTextProblem::UnknownEscape(other)));
                    }
                },
                c => key.push(c),
            }
        }
    }

    /// A definition's dotted run: a module and a definition when `::`
    /// follows it, else a definition and the members after it. Type
    /// arguments follow the definition's name directly; in the entry
    /// module's form they end the definition, so no member is read after
    /// them.
    fn definition_and_members(&mut self) -> Parsed<(DefinitionName, Vec<PathName>)> {
        let start = self.at;
        let first = self.name()?;
        if self.type_arguments_follow() {
            let definition = self.specialised(DefinitionName::new(None, first))?;
            return Ok((definition, Vec::new()));
        }
        let mut rest = Vec::new();
        while self.eat(".") {
            rest.push(self.name()?);
        }
        if !self.eat(MODULE_SEPARATOR) {
            return Ok((DefinitionName::new(None, first), rest));
        }
        let segments = std::iter::once(first).chain(rest).collect();
        let module = ModuleName::new(segments)
            .map_err(|e| PathTextError::at(start, PathTextProblem::Invalid(e)))?;
        let definition = DefinitionName::new(Some(module), self.name()?);
        if self.type_arguments_follow() {
            return Ok((self.specialised(definition)?, Vec::new()));
        }
        Ok((definition, Vec::new()))
    }

    fn type_arguments_follow(&self) -> bool {
        self.peek() == Some(TYPE_ARGUMENTS_OPEN)
    }

    /// `generic` specialised by the type arguments that follow: at least
    /// one, each a definition with no members.
    fn specialised(&mut self, generic: DefinitionName) -> Parsed<DefinitionName> {
        self.at += TYPE_ARGUMENTS_OPEN.len_utf8();
        let mut arguments = vec![self.definition(TYPE_ARGUMENTS_CLOSE)?];
        while self.eat(TYPE_ARGUMENT_SEPARATOR) {
            arguments.push(self.definition(TYPE_ARGUMENTS_CLOSE)?);
        }
        self.expect(TYPE_ARGUMENTS_CLOSE)?;
        Ok(generic.with_type_arguments(arguments))
    }

    /// A definition with no members after it, where `closer` is what is
    /// expected in place of a member.
    fn definition(&mut self, closer: &'static str) -> Parsed<DefinitionName> {
        let start = self.at;
        let (definition, members) = self.definition_and_members()?;
        if members.is_empty() {
            Ok(definition)
        } else {
            let first_dot = start + definition.name().as_str().len();
            Err(PathTextError::at(
                first_dot,
                PathTextProblem::Expected(closer),
            ))
        }
    }

    fn defs_definition(&mut self) -> Parsed<DefinitionName> {
        self.definition("]")
    }

    fn steps(&mut self, mut path: InstancePath) -> Parsed<InstancePath> {
        loop {
            let start = self.at;
            let step = match self.peek() {
                None => return Ok(path),
                Some('.') => {
                    self.at += 1;
                    PathStep::Member(self.name()?)
                }
                Some('[') => PathStep::Element(self.element()?),
                Some('/') => {
                    self.at += 1;
                    self.fixed_child(start)?
                }
                Some(_) => return Err(self.problem(PathTextProblem::TrailingText)),
            };
            path = path
                .then(step)
                .map_err(|e| PathTextError::at(start, PathTextProblem::Invalid(e)))?;
        }
    }

    fn element(&mut self) -> Parsed<PathElement> {
        self.bracketed(|parser| match parser.peek() {
            Some('"') => Ok(PathElement::Key(parser.key()?)),
            Some(c) if c.is_ascii_digit() => Ok(PathElement::Index(parser.number()?)),
            _ if parser.rest().starts_with(ELEMENT_LINK) => {
                Ok(PathElement::SetMember(parser.element_key()?))
            }
            _ => Err(parser.problem(PathTextProblem::ExpectedIndexOrKey)),
        })
    }

    fn word(&mut self) -> Parsed<Word> {
        let start = self.at;
        let run = self.run(is_word_char);
        Word::from_text(run)
            .ok_or_else(|| PathTextError::at(start, PathTextProblem::UnknownStepWord(run.into())))
    }

    fn fixed_child(&mut self, step_start: usize) -> Parsed<PathStep> {
        let bracket_follows = |parser: &Self| parser.peek() == Some('[');
        Ok(match self.word()? {
            Word::Summary => PathStep::Summary,
            Word::AsValue => PathStep::AsValue,
            Word::Defs => PathStep::Defs(self.bracketed(Self::defs_definition)?),
            Word::Constraint => PathStep::Constraint(self.bracketed(Self::number)?),
            Word::Braces => PathStep::Braces,
            Word::Purpose => PathStep::Purpose(self.bracketed(Self::number)?),
            Word::Arguments => PathStep::Arguments,
            Word::Guard => PathStep::Guard(self.bracketed(Self::number)?),
            Word::Count => PathStep::Count(self.bracketed(Self::name)?),
            Word::At => PathStep::At(self.bracketed(Self::name)?),
            Word::Connect => PathStep::Connect(self.bracketed(Self::number)?),
            Word::Auto => PathStep::Auto(self.bracketed(|parser| parser.site(step_start))?),
            Word::Made if bracket_follows(self) => PathStep::Made(self.bracketed(Self::chain)?),
            Word::Made => PathStep::MadeList,
            Word::Open if bracket_follows(self) => {
                PathStep::Open(Some(self.bracketed(Self::chain)?))
            }
            Word::Open => PathStep::Open(None),
            Word::Problem => PathStep::Problem,
            Word::Solves => PathStep::Solves,
            Word::Brep => PathStep::Brep,
            Word::Mesh => PathStep::Mesh,
            Word::Call => PathStep::Call(self.bracketed(Self::chain)?),
            Word::Tolerance => PathStep::Tolerance,
            Word::Bodies => PathStep::Bodies,
            Word::Display => PathStep::Display,
            Word::ExportSet => PathStep::ExportSet,
        })
    }

    fn site(&mut self, step_start: usize) -> Parsed<AutoSite> {
        let anchor = self.anchor()?;
        let mut segments = Vec::new();
        loop {
            let segment = if self.eat(".") {
                AutoSiteSegment::Argument(self.name()?)
            } else if self.eat("#") {
                AutoSiteSegment::Chain(self.chain()?)
            } else if self.eat("/") {
                self.placement_word()?;
                AutoSiteSegment::Placement
            } else {
                break;
            };
            segments.push(segment);
        }
        AutoSite::new(anchor, segments)
            .map_err(|e| PathTextError::at(step_start, PathTextProblem::Invalid(e)))
    }

    fn placement_word(&mut self) -> Parsed<()> {
        let start = self.at;
        if self.run(is_word_char) == Word::At.text() {
            Ok(())
        } else {
            Err(PathTextError::at(
                start,
                PathTextProblem::Expected(Word::At.text()),
            ))
        }
    }

    /// A member, with a quoted key for a keyed entry, or `connect[k]`.
    fn anchor(&mut self) -> Parsed<AutoAnchor> {
        let name = self.name()?;
        if self.peek() != Some('[') {
            return Ok(AutoAnchor::Member { name, key: None });
        }
        self.bracketed(|parser| {
            let digit_follows = parser.peek().is_some_and(|c| c.is_ascii_digit());
            if name.as_str() == Word::Connect.text() && digit_follows {
                Ok(AutoAnchor::Connect(parser.number()?))
            } else {
                let key = Some(parser.key()?);
                Ok(AutoAnchor::Member { name, key })
            }
        })
    }
}

/// Why a text is not a path's text, and the byte where it goes wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathTextError {
    offset: usize,
    problem: PathTextProblem,
}

impl PathTextError {
    fn at(offset: usize, problem: PathTextProblem) -> Self {
        Self { offset, problem }
    }

    // G-allow: structured half of a refusal, for a caller that marks the byte where a typed path's text goes wrong: the session layer's path input across the GUI boundary (#10551); read today by tests/instance_path_text.rs, while the corpus runner reports the Display
    pub fn offset(&self) -> usize {
        self.offset
    }

    // G-allow: structured half of a refusal, for a caller that answers each problem differently: the session layer's path input across the GUI boundary (#10551); read today by tests/instance_path_text.rs, while the corpus runner reports the Display
    pub fn problem(&self) -> &PathTextProblem {
        &self.problem
    }
}

impl fmt::Display for PathTextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "at byte {} of the path text: {}",
            self.offset, self.problem
        )
    }
}

impl std::error::Error for PathTextError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.problem {
            PathTextProblem::Invalid(e) => Some(e),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathTextProblem {
    Empty,
    ExpectedIdentifier,
    ExpectedNumber,
    /// `@` not followed by exactly 32 lowercase hexadecimal digits.
    ExpectedElementKey,
    ExpectedIndexOrKey,
    NonCanonicalNumber,
    NumberOutOfRange,
    Expected(&'static str),
    UnknownStepWord(String),
    UnknownEscape(char),
    UnterminatedKey,
    TrailingText,
    /// The text names parts a path cannot be built from.
    Invalid(InstancePathError),
}

impl fmt::Display for PathTextProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the text is empty"),
            Self::ExpectedIdentifier => write!(f, "expected a name"),
            Self::ExpectedNumber => write!(f, "expected a number"),
            Self::ExpectedElementKey => write!(
                f,
                "an element key is `@` and exactly 32 lowercase hexadecimal digits"
            ),
            Self::ExpectedIndexOrKey => write!(
                f,
                "expected an index, a quoted key, or `@` and a set member's key"
            ),
            Self::NonCanonicalNumber => write!(f, "a number is written without leading zeros"),
            Self::NumberOutOfRange => write!(f, "the number does not fit in 64 bits"),
            Self::Expected(token) => write!(f, "expected `{token}`"),
            Self::UnknownStepWord(word) => write!(f, "`{word}` is not a kind of step"),
            Self::UnknownEscape(c) => write!(
                f,
                "`\\{c}` is not an escape: a key escapes only a quote and a backslash"
            ),
            Self::UnterminatedKey => write!(f, "the key that opens here has no closing quote"),
            Self::TrailingText => write!(f, "expected a step or the end of the path"),
            Self::Invalid(e) => write!(f, "{e}"),
        }
    }
}
