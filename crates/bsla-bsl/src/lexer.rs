use bsla_core::{Annotation, name, pos::LineIndex};
use std::ops::Range;

/// Normalized keywords in both dialects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    Procedure,
    Function,
    EndProcedure,
    EndFunction,
    Export,
    Var,
    New,
    If,
    For,
    Each,
    In,
    To,
    While,
    Do,
    Try,
    Except,
    Then,
    Else,
    ElsIf,
    Return,
    Async,
    Await,
    Val,
    Execute,
    Eval,
    Goto,
    And,
    Or,
    Not,
    True,
    False,
    Undefined,
    Null,
    AddHandler,
    RemoveHandler,
    Raise,
    Break,
    Continue,
    EndIf,
    EndDo,
    EndTry,
}

impl Keyword {
    /// Canonical spellings for keywords in signatures, including default expressions.
    pub(crate) fn signature_text(self) -> &'static str {
        match self {
            Self::Procedure => "процедура",
            Self::Function => "функция",
            Self::EndProcedure => "конецпроцедуры",
            Self::EndFunction => "конецфункции",
            Self::Export => "экспорт",
            Self::Var => "перем",
            Self::New => "новый",
            Self::If => "если",
            Self::For => "для",
            Self::Each => "каждого",
            Self::In => "из",
            Self::To => "по",
            Self::While => "пока",
            Self::Do => "цикл",
            Self::Try => "попытка",
            Self::Except => "исключение",
            Self::Then => "тогда",
            Self::Else => "иначе",
            Self::ElsIf => "иначеесли",
            Self::Return => "возврат",
            Self::Async => "асинх",
            Self::Await => "ждать",
            Self::Val => "знач",
            Self::Execute => "выполнить",
            Self::Eval => "вычислить",
            Self::Goto => "перейти",
            Self::And => "и",
            Self::Or => "или",
            Self::Not => "не",
            Self::True => "истина",
            Self::False => "ложь",
            Self::Undefined => "неопределено",
            Self::Null => "null",
            Self::AddHandler => "добавитьобработчик",
            Self::RemoveHandler => "удалитьобработчик",
            Self::Raise => "вызватьисключение",
            Self::Break => "прервать",
            Self::Continue => "продолжить",
            Self::EndIf => "конецесли",
            Self::EndDo => "конеццикла",
            Self::EndTry => "конецпопытки",
        }
    }

    fn from_name(value: &str) -> Option<Self> {
        Some(match name::fold(value).as_str() {
            "процедура" | "procedure" => Self::Procedure,
            "функция" | "function" => Self::Function,
            "конецпроцедуры" | "endprocedure" => Self::EndProcedure,
            "конецфункции" | "endfunction" => Self::EndFunction,
            "экспорт" | "export" => Self::Export,
            "перем" | "var" => Self::Var,
            "новый" | "new" => Self::New,
            "если" | "if" => Self::If,
            "для" | "for" => Self::For,
            "каждого" | "each" => Self::Each,
            "из" | "in" => Self::In,
            "по" | "to" => Self::To,
            "пока" | "while" => Self::While,
            "цикл" | "do" => Self::Do,
            "попытка" | "try" => Self::Try,
            "исключение" | "except" => Self::Except,
            "тогда" | "then" => Self::Then,
            "иначе" | "else" => Self::Else,
            "иначеесли" | "elsif" => Self::ElsIf,
            "возврат" | "return" => Self::Return,
            "асинх" | "async" => Self::Async,
            "ждать" | "await" => Self::Await,
            "знач" | "val" => Self::Val,
            "выполнить" | "execute" => Self::Execute,
            "вычислить" | "eval" => Self::Eval,
            "перейти" | "goto" => Self::Goto,
            "и" | "and" => Self::And,
            "или" | "or" => Self::Or,
            "не" | "not" => Self::Not,
            "истина" | "true" => Self::True,
            "ложь" | "false" => Self::False,
            "неопределено" | "undefined" => Self::Undefined,
            "null" => Self::Null,
            "добавитьобработчик" | "addhandler" => Self::AddHandler,
            "удалитьобработчик" | "removehandler" => Self::RemoveHandler,
            "вызватьисключение" | "raise" => Self::Raise,
            "прервать" | "break" => Self::Break,
            "продолжить" | "continue" => Self::Continue,
            "конецесли" | "endif" => Self::EndIf,
            "конеццикла" | "enddo" => Self::EndDo,
            "конецпопытки" | "endtry" => Self::EndTry,
            _ => return None,
        })
    }
}

/// Delimiters and operators. Keep unknown characters for parser recovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Punct {
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Semicolon,
    Dot,
    Colon,
    Equal,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    NotEqual,
    Question,
    Other(char),
}

/// Preprocessor directive kind. Preserve all conditional branches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Directive {
    If,
    ElsIf,
    Else,
    EndIf,
    Region,
    EndRegion,
    Insert,
    EndInsert,
    Delete,
    EndDelete,
    Use,
    Other,
}

impl Directive {
    fn from_name(value: &str) -> Self {
        match name::fold(value).as_str() {
            "если" | "if" => Self::If,
            "иначеесли" | "elsif" => Self::ElsIf,
            "иначе" | "else" => Self::Else,
            "конецесли" | "endif" => Self::EndIf,
            "область" | "region" => Self::Region,
            "конецобласти" | "endregion" => Self::EndRegion,
            "вставка" | "insert" => Self::Insert,
            "конецвставки" | "endinsert" => Self::EndInsert,
            "удаление" | "delete" => Self::Delete,
            "конецудаления" | "enddelete" => Self::EndDelete,
            "использовать" | "use" => Self::Use,
            _ => Self::Other,
        }
    }
}

/// Token category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Ident,
    Keyword(Keyword),
    Number,
    String,
    Date,
    Punct(Punct),
    Annotation,
    Preprocessor(Directive),
    Comment,
    Label,
}

/// Half-open byte range in the source. Whitespace has no tokens of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
}

impl Token {
    /// Token text, or an empty string if the source does not match.
    pub fn text<'a>(&self, text: &'a str) -> &'a str {
        text.get(self.start..self.end).unwrap_or("")
    }

    /// Start position with a one-based line and a zero-based UTF-16 column.
    pub fn position(&self, index: &LineIndex) -> Option<(u32, u32)> {
        index.position(self.start)
    }

    /// Original annotation name without the ampersand.
    pub fn annotation_name<'a>(&self, text: &'a str) -> Option<&'a str> {
        if self.kind != TokenKind::Annotation {
            return None;
        }
        let value = self.text(text).strip_prefix('&')?;
        let end = value.find(|c: char| !ident_continue(c)).unwrap_or(value.len());
        Some(&value[..end])
    }

    /// Annotation argument without parentheses. Decode string arguments, including doubled quotes.
    pub fn annotation_argument(&self, text: &str) -> Option<String> {
        if self.kind != TokenKind::Annotation {
            return None;
        }
        let value = self.text(text);
        let argument = value.get(value.find('(')? + 1..)?.strip_suffix(')')?.trim();
        Some(
            argument
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .map(|s| s.replace("\"\"", "\""))
                .unwrap_or_else(|| argument.to_owned()),
        )
    }

    /// Annotation in the shared model format.
    pub fn annotation(&self, text: &str) -> Option<Annotation> {
        Some(Annotation {
            name: self.annotation_name(text)?.into(),
            argument: self.annotation_argument(text),
        })
    }
}

/// Source error with byte offset and LSP position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LexError {
    pub offset: usize,
    pub line: u32,
    pub col: u32,
    pub message: String,
}

/// Tokens, errors and deleted ranges, excluding the enclosing directives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LexOutput {
    pub tokens: Vec<Token>,
    pub errors: Vec<LexError>,
    pub deleted: Vec<Range<usize>>,
}

impl LexOutput {
    /// Check whether the token belongs to a deletion block.
    pub fn is_deleted(&self, token: &Token) -> bool {
        let at = self.deleted.partition_point(|range| range.end <= token.start);
        self.deleted
            .get(at)
            .is_some_and(|range| range.contains(&token.start))
    }
}

fn ident_start(c: char) -> bool {
    bsla_core::name::identifier_start(c)
}
fn ident_continue(c: char) -> bool {
    bsla_core::name::identifier_continue(c)
}

pub(crate) fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars.next().is_some_and(ident_start) && chars.all(ident_continue)
}
fn skip_horizontal(text: &str, mut at: usize) -> usize {
    while let Some(c) = text[at..].chars().next() {
        if !c.is_whitespace() || matches!(c, '\r' | '\n') {
            break;
        }
        at += c.len_utf8();
    }
    at
}
fn line_end(text: &str, at: usize) -> usize {
    text[at..].find(['\r', '\n']).map_or(text.len(), |n| at + n)
}
fn after_newline(text: &str, at: usize) -> usize {
    at + if text.as_bytes().get(at..at + 2) == Some(b"\r\n") {
        2
    } else {
        1
    }
}

struct Lexer<'a> {
    text: &'a str,
    at: usize,
    output: LexOutput,
    errors: Vec<(usize, &'static str)>,
}

impl Lexer<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }
    fn bump(&mut self) {
        if let Some(c) = self.peek() {
            self.at += c.len_utf8();
        }
    }
    fn word(&mut self) {
        while self.peek().is_some_and(ident_continue) {
            self.bump();
        }
    }

    fn string(&mut self) {
        let start = self.at;
        self.bump();
        while let Some(c) = self.peek() {
            match c {
                '"' => {
                    self.bump();
                    if self.peek() == Some('"') {
                        self.bump();
                    } else {
                        return;
                    }
                }
                '\r' | '\n' => {
                    // Blank lines and comments may precede a continuation.
                    let mut next = after_newline(self.text, self.at);
                    loop {
                        next = skip_horizontal(self.text, next);
                        if self.text[next..].starts_with('|') {
                            self.at = next + 1;
                            break;
                        }
                        let end = line_end(self.text, next);
                        if (next == end || self.text[next..].starts_with("//")) && end < self.text.len() {
                            next = after_newline(self.text, end);
                        } else {
                            self.errors.push((start, "Unterminated string literal"));
                            return;
                        }
                    }
                }
                _ => self.bump(),
            }
        }
        self.errors.push((start, "Unterminated string literal"));
    }

    fn date(&mut self) {
        let start = self.at;
        self.bump();
        while self.peek().is_some_and(|c| !matches!(c, '\'' | '\r' | '\n')) {
            self.bump();
        }
        if self.peek() == Some('\'') {
            self.bump();
        } else {
            self.errors.push((start, "Unterminated date literal"));
        }
    }

    fn annotation(&mut self) {
        self.bump();
        self.word();
        let name_end = self.at;
        self.at = skip_horizontal(self.text, self.at);
        if self.peek() != Some('(') {
            self.at = name_end;
            return;
        }
        let start = self.at;
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            match c {
                '"' => self.string(),
                '\'' => self.date(),
                '(' => {
                    depth += 1;
                    self.bump();
                }
                ')' => {
                    depth -= 1;
                    self.bump();
                    if depth == 0 {
                        return;
                    }
                }
                '/' if self.text[self.at..].starts_with("//") => self.at = line_end(self.text, self.at),
                _ => self.bump(),
            }
        }
        self.errors.push((start, "Unclosed annotation argument"));
    }

    fn next(&mut self) -> TokenKind {
        let start = self.at;
        let c = self.peek().unwrap_or('\0');
        match c {
            '/' if self.text[self.at..].starts_with("//") => {
                self.at = line_end(self.text, self.at);
                TokenKind::Comment
            }
            '"' => {
                self.string();
                TokenKind::String
            }
            '\'' => {
                self.date();
                TokenKind::Date
            }
            '#' => {
                self.bump();
                self.at = skip_horizontal(self.text, self.at);
                let word_start = self.at;
                self.word();
                let directive = Directive::from_name(&self.text[word_start..self.at]);
                self.at = line_end(self.text, self.at);
                TokenKind::Preprocessor(directive)
            }
            '&' => {
                self.annotation();
                TokenKind::Annotation
            }
            '~' => {
                self.bump();
                self.word();
                if self.peek() == Some(':') {
                    self.bump();
                }
                TokenKind::Label
            }
            c if ident_start(c) => {
                self.word();
                Keyword::from_name(&self.text[start..self.at]).map_or(TokenKind::Ident, TokenKind::Keyword)
            }
            c if c.is_ascii_digit() => {
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.bump();
                }
                if self.peek() == Some('.')
                    && self.text[self.at + 1..].starts_with(|c: char| c.is_ascii_digit())
                {
                    self.bump();
                    while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                        self.bump();
                    }
                }
                TokenKind::Number
            }
            _ => {
                self.bump();
                let punct = match c {
                    '(' => Punct::LParen,
                    ')' => Punct::RParen,
                    '[' => Punct::LBracket,
                    ']' => Punct::RBracket,
                    ',' => Punct::Comma,
                    ';' => Punct::Semicolon,
                    '.' => Punct::Dot,
                    ':' => Punct::Colon,
                    '=' => Punct::Equal,
                    '+' => Punct::Plus,
                    '-' => Punct::Minus,
                    '*' => Punct::Star,
                    '/' => Punct::Slash,
                    '%' => Punct::Percent,
                    '?' => Punct::Question,
                    '<' if self.peek() == Some('=') => {
                        self.bump();
                        Punct::LessEqual
                    }
                    '<' if self.peek() == Some('>') => {
                        self.bump();
                        Punct::NotEqual
                    }
                    '>' if self.peek() == Some('=') => {
                        self.bump();
                        Punct::GreaterEqual
                    }
                    '<' => Punct::Less,
                    '>' => Punct::Greater,
                    _ => {
                        self.errors.push((start, "Unknown BSL character"));
                        Punct::Other(c)
                    }
                };
                TokenKind::Punct(punct)
            }
        }
    }
}

/// Tokenize arbitrary UTF-8 input. Keep available tokens and continue after errors.
pub fn lex(text: &str) -> LexOutput {
    let mut lexer = Lexer {
        text,
        at: 0,
        output: LexOutput::default(),
        errors: Vec::new(),
    };
    let mut deletion: Option<(usize, usize)> = None;
    let mut depth = 0usize;
    while let Some(c) = lexer.peek() {
        if c.is_whitespace() || (lexer.at == 0 && c == '\u{feff}') {
            lexer.bump();
            continue;
        }
        let start = lexer.at;
        let kind = lexer.next();
        match kind {
            TokenKind::Preprocessor(Directive::Delete) => {
                if depth == 0 {
                    deletion = Some((start, lexer.at));
                }
                depth += 1;
            }
            TokenKind::Preprocessor(Directive::EndDelete) => {
                if depth == 0 {
                    lexer
                        .errors
                        .push((start, "End of deletion block without a matching start"));
                } else {
                    depth -= 1;
                    if depth == 0 {
                        if let Some((_, begin)) = deletion.take() {
                            lexer.output.deleted.push(begin..start);
                        }
                    }
                }
            }
            _ => {}
        }
        lexer.output.tokens.push(Token {
            kind,
            start,
            end: lexer.at,
        });
    }
    if let Some((start, begin)) = deletion {
        lexer.output.deleted.push(begin..text.len());
        lexer.errors.push((start, "Unclosed deletion block"));
    }
    if !lexer.errors.is_empty() {
        let index = LineIndex::new(text);
        lexer.output.errors = lexer
            .errors
            .into_iter()
            .map(|(offset, message)| {
                let (line, col) = index.position(offset).unwrap_or((1, 0));
                LexError {
                    offset,
                    line,
                    col,
                    message: message.into(),
                }
            })
            .collect();
    }
    lexer.output
}
