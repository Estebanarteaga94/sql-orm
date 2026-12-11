//! Offline analysis of a single static SELECT. Ranges index the original UTF-8 literal.
mod catalog;
pub use catalog::{Catalog, CheckedColumn, CheckedSelect};

use crate::parameters::ParameterIndices;
use sqlparser::{
    dialect::MsSqlDialect,
    keywords::Keyword,
    tokenizer::{Location, Token, Tokenizer, Word},
};
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub enum DiagnosticKind {
    Syntax,
    Unsupported,
    Parameters,
    Catalog,
}

#[derive(Debug)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub range: Range<usize>,
    pub message: String,
}

#[derive(Debug)]
pub struct StaticSelect<'a> {
    pub sql: &'a str,
    /// One range per selected item, including its alias.
    pub projections: Vec<Range<usize>>,
    /// FROM source followed by join sources, including their aliases.
    pub sources: Vec<Range<usize>>,
    pub parameters: Vec<Range<usize>>,
}

#[derive(Debug)]
struct Name {
    qualifier: Option<String>,
    value: String,
    range: Range<usize>,
}

#[derive(Debug)]
enum Operand {
    Column(Name),
    Literal(Range<usize>),
    Star,
}

#[derive(Debug, Default)]
struct Bindings {
    projections: Vec<(Operand, Option<String>)>,
    sources: Vec<(Name, Option<String>, bool)>,
    // Each ON sees sources declared through its own join. WHERE sees all sources.
    predicates: Vec<(Name, usize)>,
}

struct Lexeme {
    token: Token,
    range: Range<usize>,
}

/// Parses the documented static SELECT subset and checks positional parameter arity.
pub fn analyze(sql: &str, supplied: usize) -> Result<StaticSelect<'_>, Diagnostic> {
    parse(sql, supplied).map(|(select, _)| select)
}

fn parse(sql: &str, supplied: usize) -> Result<(StaticSelect<'_>, Bindings), Diagnostic> {
    // sqlparser locations count Unicode characters, while Rust slices use bytes.
    let mut offsets = Vec::new();
    let mut lines = vec![0];
    for (index, (byte, ch)) in sql.char_indices().enumerate() {
        offsets.push(byte);
        if ch == '\n' {
            lines.push(index + 1);
        }
    }
    offsets.push(sql.len());
    let byte = |loc: Location| offsets[lines[loc.line as usize - 1] + loc.column as usize - 1];
    let spanned = Tokenizer::new(&MsSqlDialect {}, sql)
        .tokenize_with_location()
        .map_err(|e| {
            let start = byte(e.location);
            Diagnostic {
                kind: DiagnosticKind::Syntax,
                range: start..start + sql[start..].chars().next().map_or(0, char::len_utf8),
                message: e.message,
            }
        })?;
    let mut tokens = Vec::with_capacity(spanned.len() + 1);
    for item in spanned {
        let range = byte(item.span.start)..byte(item.span.end);
        let text = &sql[range.clone()];
        if matches!(item.token, Token::Whitespace(_)) {
            // The upstream MSSQL tokenizer ends -- comments only on LF. SQL
            // Server and raw() also recognize CR; never hide a second statement.
            if text.starts_with("--") && text.trim_end_matches(['\r', '\n']).contains('\r') {
                return Err(Diagnostic {
                    kind: DiagnosticKind::Unsupported,
                    range,
                    message: "use LF or CRLF to terminate line comments".into(),
                });
            }
            if text
                .strip_prefix("/*")
                .is_some_and(|body| body.contains("/*"))
            {
                return Err(Diagnostic {
                    kind: DiagnosticKind::Unsupported,
                    range,
                    message: "nested comments are outside the static SELECT subset".into(),
                });
            }
            continue;
        }
        tokens.push(Lexeme {
            token: item.token,
            range,
        });
    }
    tokens.push(Lexeme {
        token: Token::EOF,
        range: sql.len()..sql.len(),
    });
    Reader {
        tokens,
        pos: 0,
        indices: ParameterIndices::default(),
        bindings: Bindings::default(),
        result: StaticSelect {
            sql,
            projections: vec![],
            sources: vec![],
            parameters: vec![],
        },
    }
    .select(supplied)
}

struct Reader<'a> {
    tokens: Vec<Lexeme>,
    pos: usize,
    indices: ParameterIndices,
    bindings: Bindings,
    result: StaticSelect<'a>,
}

impl<'a> Reader<'a> {
    fn current(&self) -> &Lexeme {
        &self.tokens[self.pos]
    }

    fn error(&self, kind: DiagnosticKind, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            kind,
            range: self.current().range.clone(),
            message: message.into(),
        }
    }

    fn eat(&mut self, token: Token) -> bool {
        if self.current().token != token {
            return false;
        }
        self.pos += 1;
        true
    }

    fn keyword(&self) -> Keyword {
        match &self.current().token {
            Token::Word(w) => w.keyword,
            _ => Keyword::NoKeyword,
        }
    }

    fn eat_word(&mut self, word: Keyword) -> bool {
        if self.keyword() != word {
            return false;
        }
        self.pos += 1;
        true
    }

    fn require(&mut self, word: Keyword) -> Result<(), Diagnostic> {
        if self.eat_word(word) {
            return Ok(());
        }
        Err(self.error(DiagnosticKind::Syntax, format!("expected {word:?}")))
    }

    fn identifier(&mut self) -> Result<String, Diagnostic> {
        if let Token::Word(Word {
            keyword: Keyword::NoKeyword | Keyword::ID | Keyword::NAME,
            value,
            quote_style,
            ..
        }) = &self.current().token
        {
            let regular = value.chars().all(|c| c.is_alphanumeric() || c == '_');
            if !value.is_empty()
                && (*quote_style == Some('[') || (quote_style.is_none() && regular))
            {
                let name = value.clone();
                self.pos += 1;
                return Ok(name);
            }
        }
        Err(self.error(
            DiagnosticKind::Syntax,
            "expected an identifier (use brackets for keyword names)",
        ))
    }

    fn name(&mut self) -> Result<Name, Diagnostic> {
        let start = self.current().range.start;
        let first = self.identifier()?;
        let (qualifier, value) = if self.eat(Token::Period) {
            (Some(first), self.identifier()?)
        } else {
            (None, first)
        };
        Ok(Name {
            qualifier,
            value,
            range: start..self.tokens[self.pos - 1].range.end,
        })
    }

    fn alias(&mut self) -> Result<Option<String>, Diagnostic> {
        self.eat_word(Keyword::AS)
            .then(|| self.identifier())
            .transpose()
    }

    fn operand(&mut self) -> Result<Operand, Diagnostic> {
        let item = self.current();
        let raw = &self.result.sql[item.range.clone()];
        match &item.token {
            Token::Word(w) if w.quote_style.is_none() && raw.starts_with('@') => {
                let digits = raw
                    .strip_prefix("@P")
                    .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or_else(|| {
                        self.error(
                            DiagnosticKind::Unsupported,
                            "expected positional parameter @Pn",
                        )
                    })?;
                let range = item.range.clone();
                self.indices.record(digits).map_err(|e| Diagnostic {
                    kind: DiagnosticKind::Parameters,
                    range: range.clone(),
                    message: e.to_string(),
                })?;
                self.result.parameters.push(range);
            }
            Token::Number(_, _) if raw.bytes().all(|b| b.is_ascii_digit()) => {}
            Token::SingleQuotedString(_) | Token::NationalStringLiteral(_) => {}
            Token::Word(_) if self.keyword() == Keyword::NULL => {}
            Token::Word(_) if self.tokens[self.pos + 1].token == Token::LParen => {
                return Err(self.error(
                    DiagnosticKind::Unsupported,
                    "function calls are outside the static SELECT subset",
                ));
            }
            Token::LParen
            | Token::Word(Word {
                keyword: Keyword::CASE,
                ..
            }) => {
                return Err(self.error(
                    DiagnosticKind::Unsupported,
                    "complex expressions are outside the static SELECT subset",
                ));
            }
            Token::Word(_) => {
                let name = self.name()?;
                if self.current().token == Token::LParen {
                    return Err(self.error(
                        DiagnosticKind::Unsupported,
                        "function calls are outside the static SELECT subset",
                    ));
                }
                return Ok(Operand::Column(name));
            }
            _ => {
                return Err(self.error(
                    DiagnosticKind::Syntax,
                    "expected a column, literal or @Pn parameter",
                ));
            }
        }
        self.pos += 1;
        Ok(Operand::Literal(self.tokens[self.pos - 1].range.clone()))
    }

    fn source(&mut self, outer: bool) -> Result<(), Diagnostic> {
        let start = self.current().range.start;
        if self.current().token == Token::LParen {
            return Err(self.error(
                DiagnosticKind::Unsupported,
                "derived tables are outside the static SELECT subset",
            ));
        }
        let name = self.name()?;
        let alias = self.alias()?;
        self.bindings.sources.push((name, alias, outer));
        self.result
            .sources
            .push(start..self.tokens[self.pos - 1].range.end);
        Ok(())
    }

    fn predicate_operand(&mut self) -> Result<(), Diagnostic> {
        if let Operand::Column(name) = self.operand()? {
            self.bindings
                .predicates
                .push((name, self.bindings.sources.len()));
        }
        Ok(())
    }

    fn predicates(&mut self) -> Result<(), Diagnostic> {
        loop {
            self.predicate_operand()?;
            match self.current().token {
                Token::Eq | Token::Neq | Token::Lt | Token::Gt | Token::LtEq | Token::GtEq => {
                    self.pos += 1
                }
                _ if matches!(
                    self.keyword(),
                    Keyword::IS | Keyword::IN | Keyword::LIKE | Keyword::BETWEEN | Keyword::NOT
                ) =>
                {
                    return Err(self.error(
                        DiagnosticKind::Unsupported,
                        "predicate outside the static SELECT subset",
                    ));
                }
                _ => {
                    return Err(
                        self.error(DiagnosticKind::Syntax, "expected a comparison operator")
                    );
                }
            }
            self.predicate_operand()?;
            if !self.eat_word(Keyword::AND) {
                return Ok(());
            }
        }
    }

    fn select(mut self, supplied: usize) -> Result<(StaticSelect<'a>, Bindings), Diagnostic> {
        use Keyword::*;
        if matches!(
            self.keyword(),
            INSERT | UPDATE | DELETE | MERGE | WITH | CREATE | DROP | EXEC
        ) {
            return Err(self.error(
                DiagnosticKind::Unsupported,
                "only a single static SELECT is supported",
            ));
        }
        self.require(SELECT)?;
        if matches!(self.keyword(), TOP | DISTINCT | ALL) {
            return Err(self.error(
                DiagnosticKind::Unsupported,
                "SELECT modifiers are outside the static subset",
            ));
        }
        loop {
            let start = self.current().range.start;
            let projection = if self.eat(Token::Mul) {
                (Operand::Star, None)
            } else {
                (self.operand()?, self.alias()?)
            };
            self.bindings.projections.push(projection);
            self.result
                .projections
                .push(start..self.tokens[self.pos - 1].range.end);
            if !self.eat(Token::Comma) {
                break;
            }
        }
        if self.eat_word(FROM) {
            self.source(false)?;
            while matches!(self.keyword(), INNER | LEFT | JOIN) {
                let outer = self.eat_word(LEFT);
                if outer {
                    self.eat_word(OUTER);
                } else {
                    self.eat_word(INNER);
                }
                self.require(JOIN)?;
                self.source(outer)?;
                self.require(ON)?;
                self.predicates()?;
            }
        }
        if self.eat_word(WHERE) {
            self.predicates()?;
        }
        let terminated = self.eat(Token::SemiColon);
        if self.current().token != Token::EOF {
            let unsupported = terminated
                || matches!(
                    self.keyword(),
                    INTO | GROUP | UNION | ORDER | HAVING | OPTION | RIGHT | FULL | CROSS | OR
                )
                || sqlparser::parser::Parser::parse_sql(&MsSqlDialect {}, self.result.sql).is_ok();
            return Err(if unsupported {
                self.error(
                    DiagnosticKind::Unsupported,
                    "clause or batch outside the static SELECT subset",
                )
            } else {
                self.error(DiagnosticKind::Syntax, "unexpected token in static SELECT")
            });
        }
        self.indices
            .validate_count(supplied)
            .map_err(|e| Diagnostic {
                kind: DiagnosticKind::Parameters,
                range: self
                    .indices
                    .offending_index(supplied)
                    .and_then(|index| {
                        self.result
                            .parameters
                            .iter()
                            .find(|range| {
                                self.result.sql[range.start + 2..range.end].parse::<usize>()
                                    == Ok(index)
                            })
                            .cloned()
                    })
                    .unwrap_or_else(|| self.current().range.clone()),
                message: e.to_string(),
            })?;
        Ok((self.result, self.bindings))
    }
}
