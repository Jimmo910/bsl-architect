use crate::{Directive, Keyword as K, LexOutput, Punct as P, Token, TokenKind as T};
use bsla_core::{
    Annotation, MdObject, Method, MethodContext, MethodKind, Module, ModuleFile, ModuleKind, ModuleVar,
    Param, Project, Span, Visibility, hash, name, pos::LineIndex, sketch,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::{Deref, Range},
};
use unicode_normalization::UnicodeNormalization;

/// Method and half-open body range in the original `LexOutput::tokens`. Access `Method` fields via `Deref`. The
/// body excludes the opening and closing keywords.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodSyntax {
    pub method: Method,
    pub body: Range<usize>,
}

impl Deref for MethodSyntax {
    type Target = Method;
    fn deref(&self) -> &Self::Target {
        &self.method
    }
}

/// Structural error with byte offset and LSP position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub offset: usize,
    pub line: u32,
    pub col: u32,
    pub message: String,
}

/// Module structure. All ranges refer to the original tokens, including comments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModuleSyntax {
    pub methods: Vec<MethodSyntax>,
    pub module_vars: Vec<ModuleVar>,
    /// Span of statements outside methods, usually a single initialization section after the methods.
    pub body: Option<Range<usize>>,
    /// Exact disjoint body ranges when statements also occur between methods.
    pub body_ranges: Vec<Range<usize>>,
    pub errors: Vec<SyntaxError>,
}

struct Parser<'a> {
    text: &'a str,
    lexed: &'a LexOutput,
    index: LineIndex,
    active: Vec<usize>,
    conditions: Vec<ConditionalGroup>,
    regions: BTreeMap<usize, Vec<String>>,
    at: usize,
    output: ModuleSyntax,
}

struct ConditionalGroup {
    branches: Vec<Range<usize>>,
    closing: usize,
}

/// Record branch boundaries as significant token indices without evaluating conditions.
fn active_tokens(lexed: &LexOutput) -> (Vec<usize>, Vec<ConditionalGroup>) {
    let mut active = Vec::new();
    let mut groups = Vec::new();
    let mut stack: Vec<Vec<Range<usize>>> = Vec::new();
    for (i, token) in lexed.tokens.iter().enumerate() {
        if lexed.is_deleted(token) {
            continue;
        }
        match token.kind {
            T::Preprocessor(Directive::If) => {
                stack.push(std::iter::once(active.len()..active.len()).collect());
            }
            T::Preprocessor(Directive::ElsIf | Directive::Else) => {
                if let Some(branches) = stack.last_mut() {
                    if let Some(last) = branches.last_mut() {
                        last.end = active.len();
                    }
                    branches.push(active.len()..active.len());
                }
            }
            T::Preprocessor(Directive::EndIf) => {
                if let Some(mut branches) = stack.pop() {
                    if let Some(last) = branches.last_mut() {
                        last.end = active.len();
                    }
                    groups.push(ConditionalGroup { branches, closing: i });
                }
            }
            T::Comment | T::Preprocessor(_) => {}
            _ => active.push(i),
        }
    }
    (active, groups)
}

impl Parser<'_> {
    fn token(&self, at: usize) -> Option<&Token> {
        self.active.get(at).and_then(|i| self.lexed.tokens.get(*i))
    }
    fn kind(&self, at: usize) -> Option<T> {
        self.token(at).map(|t| t.kind)
    }
    fn original(&self, at: usize) -> usize {
        self.active.get(at).copied().unwrap_or(self.lexed.tokens.len())
    }
    fn after_dot(&self, at: usize) -> bool {
        at > 0 && self.kind(at - 1) == Some(T::Punct(P::Dot))
    }
    fn position(&self, at: usize) -> (u32, u32) {
        self.index
            .position(self.token(at).map_or(self.text.len(), |t| t.start))
            .unwrap_or((1, 0))
    }
    fn error(&mut self, at: usize, message: &str) {
        let offset = self.token(at).map_or(self.text.len(), |t| t.start);
        let (line, col) = self.position(at);
        self.output.errors.push(SyntaxError {
            offset,
            line,
            col,
            message: message.into(),
        });
    }

    fn method_boundary(&self, at: usize) -> bool {
        !self.after_dot(at)
            && matches!(
                self.kind(at),
                Some(T::Keyword(
                    K::Procedure | K::Function | K::EndProcedure | K::EndFunction | K::Async
                ))
            )
    }

    fn alternative_branch(&self, start: usize, at: usize) -> bool {
        self.conditions.iter().any(|group| {
            let first = group.branches.iter().position(|branch| branch.contains(&start));
            let next = group.branches.iter().position(|branch| branch.contains(&at));
            matches!((first, next), (Some(first), Some(next)) if first != next)
        })
    }

    fn first_header_branch(&self, begin: usize, end: usize, at: usize) -> bool {
        !self.conditions.iter().any(|g| {
            g.branches.first().is_some_and(|b| b.start >= begin)
                && g.branches.last().is_some_and(|b| b.end <= end)
                && g.branches.iter().skip(1).any(|b| b.contains(&at))
        })
    }

    fn skip_parameter_value(&mut self, parameter_start: usize) {
        let mut depth = 0usize;
        while let Some(kind) = self.kind(self.at) {
            if self.method_boundary(self.at)
                || (depth == 0
                    && (matches!(kind, T::Punct(P::Comma | P::RParen))
                        || self.alternative_branch(parameter_start, self.at)))
            {
                break;
            }
            match kind {
                T::Punct(P::LParen | P::LBracket) => depth += 1,
                T::Punct(P::RParen | P::RBracket) => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.at += 1;
        }
    }

    fn header_only(&self, range: &Range<usize>) -> bool {
        let mut at = range.start;
        while self.kind(at) == Some(T::Annotation) && at < range.end {
            at += 1;
        }
        if self.kind(at) == Some(T::Keyword(K::Async)) {
            at += 1;
        }
        if !matches!(self.kind(at), Some(T::Keyword(K::Procedure | K::Function)))
            || self.kind(at + 1) != Some(T::Ident)
            || self.kind(at + 2) != Some(T::Punct(P::LParen))
        {
            return false;
        }
        at += 3;
        let mut depth = 1usize;
        while at < range.end && depth > 0 {
            match self.kind(at) {
                Some(T::Punct(P::LParen)) => depth += 1,
                Some(T::Punct(P::RParen)) => depth -= 1,
                _ => {}
            }
            at += 1;
        }
        if self.kind(at) == Some(T::Keyword(K::Export)) {
            at += 1;
        }
        depth == 0 && at == range.end
    }

    fn vars(&mut self) -> Vec<ModuleVar> {
        self.at += 1;
        let mut vars = Vec::new();
        loop {
            if self.kind(self.at) != Some(T::Ident) {
                self.error(self.at, "Expected a variable name");
                break;
            }
            let name = self.token(self.at).map_or("", |t| t.text(self.text)).to_owned();
            let line = self.position(self.at).0;
            self.at += 1;
            let export = self.kind(self.at) == Some(T::Keyword(K::Export));
            if export {
                self.at += 1;
            }
            vars.push(ModuleVar { name, export, line });
            match self.kind(self.at) {
                Some(T::Punct(P::Comma)) => self.at += 1,
                Some(T::Punct(P::Semicolon)) => {
                    self.at += 1;
                    break;
                }
                _ => {
                    self.error(
                        self.at,
                        "Expected a comma or semicolon in the variable declaration",
                    );
                    break;
                }
            }
        }
        vars
    }

    fn method(&mut self, annotations: Vec<Annotation>, declaration_start: usize) {
        let begin = self.at;
        let is_async = self.kind(self.at) == Some(T::Keyword(K::Async));
        if is_async {
            self.at += 1;
        }
        let declaration = self.at;
        let kind = match self.kind(self.at) {
            Some(T::Keyword(K::Procedure)) => MethodKind::Procedure,
            Some(T::Keyword(K::Function)) => MethodKind::Function,
            _ => {
                self.error(self.at, "Expected a method declaration after Async");
                return;
            }
        };
        self.at += 1;
        if self.kind(self.at) != Some(T::Ident) {
            self.error(self.at, "Expected a method name");
            return;
        }
        let method_name = self.token(self.at).map_or("", |t| t.text(self.text)).to_owned();
        let (name_line, name_col) = self.position(self.at);
        self.at += 1;
        let mut params = Vec::new();
        let mut parameters = Vec::new();
        if self.kind(self.at) == Some(T::Punct(P::LParen)) {
            self.at += 1;
            let mut after_comma = false;
            loop {
                // Use the first branch of each conditional part of the signature for parameters.
                while let Some(end) = self
                    .conditions
                    .iter()
                    .find(|g| {
                        g.branches.first().is_some_and(|b| b.start > begin)
                            && g.branches.iter().skip(1).any(|b| b.contains(&self.at))
                    })
                    .and_then(|g| g.branches.last().map(|b| b.end))
                {
                    self.at = end;
                }
                if self.kind(self.at) == Some(T::Punct(P::RParen)) {
                    if after_comma {
                        self.error(self.at, "Missing parameter after comma");
                    }
                    break;
                }
                if self.method_boundary(self.at) || self.kind(self.at).is_none() {
                    break;
                }
                let parameter_start = self.at;
                let by_value = self.kind(self.at) == Some(T::Keyword(K::Val));
                if by_value {
                    self.at += 1;
                }
                if self.kind(self.at) == Some(T::Ident) {
                    let name = self.token(self.at).map_or("", |t| t.text(self.text)).to_owned();
                    params.push(name.clone());
                    let mut default = None;
                    self.at += 1;
                    if self.kind(self.at) == Some(T::Punct(P::Equal)) {
                        self.at += 1;
                        if matches!(self.kind(self.at), Some(T::Punct(P::Comma | P::RParen))) {
                            self.error(self.at, "Expected a default parameter value");
                        }
                        let value_start = self.at;
                        self.skip_parameter_value(parameter_start);
                        default = Some(
                            (value_start..self.at)
                                .filter(|at| self.first_header_branch(begin, self.at, *at))
                                .filter_map(|at| self.token(at))
                                .map(|token| match token.kind {
                                    T::Keyword(keyword) => keyword.signature_text().into(),
                                    _ => normalize(self.text, token),
                                })
                                .collect::<Vec<String>>()
                                .join("\n"),
                        );
                    } else if !matches!(self.kind(self.at), Some(T::Punct(P::Comma | P::RParen)))
                        && !self.alternative_branch(parameter_start, self.at)
                    {
                        self.error(
                            self.at,
                            "Expected a comma, a default value or the end of the parameter list",
                        );
                        self.skip_parameter_value(parameter_start);
                    }
                    parameters.push(Param {
                        name,
                        by_value,
                        default,
                    });
                } else {
                    self.error(
                        self.at,
                        if by_value {
                            "Expected a parameter name after Val"
                        } else {
                            "Expected a parameter name"
                        },
                    );
                    self.skip_parameter_value(parameter_start);
                }
                if self.kind(self.at) == Some(T::Punct(P::Comma)) {
                    self.at += 1;
                    after_comma = true;
                } else if self.alternative_branch(parameter_start, self.at) {
                    if let Some(end) = self
                        .conditions
                        .iter()
                        .find(|g| {
                            g.branches.first().is_some_and(|b| b.contains(&parameter_start))
                                && g.branches.iter().skip(1).any(|b| b.contains(&self.at))
                        })
                        .and_then(|g| g.branches.last().map(|b| b.end))
                    {
                        self.at = end;
                        if self.kind(self.at) == Some(T::Punct(P::Comma)) {
                            self.at += 1;
                        }
                    }

                    // Mutually exclusive parameters need no intervening comma in the source.
                    after_comma = false;
                } else {
                    break;
                }
            }
            if self.kind(self.at) == Some(T::Punct(P::RParen)) {
                self.at += 1;
            } else {
                self.error(self.at, "Unclosed method parameter list");
            }
        } else {
            self.error(self.at, "Expected a method parameter list");
        }
        let export = self.kind(self.at) == Some(T::Keyword(K::Export));
        if export {
            self.at += 1;
        }
        let header_end = self.at;
        let mut body_start = self.original(header_end.saturating_sub(1)) + 1;
        let mut alternate_header = false;
        for group in &self.conditions {
            if group.branches.len() > 1
                && group
                    .branches
                    .iter()
                    .any(|b| b.contains(&begin) && b.end == header_end)
                && group.branches.iter().all(|b| self.header_only(b))
            {
                // Each branch contains only a signature. The body and closing keyword follow #EndIf and apply to
                // all branches.
                alternate_header = true;
                self.at = group.branches.last().map_or(header_end, |b| b.end);
                body_start = group.closing + 1;
                break;
            }
            if group
                .branches
                .first()
                .is_some_and(|b| b.start >= begin && b.start < header_end)
                && group.branches.last().is_some_and(|b| b.end == header_end)
            {
                // The directive ends a conditional part of the signature, such as Export.
                body_start = body_start.max(group.closing + 1);
            }
        }
        while let Some(kind) = self.kind(self.at) {
            if !self.after_dot(self.at)
                && matches!(
                    kind,
                    T::Keyword(K::EndProcedure | K::EndFunction | K::Procedure | K::Function | K::Async)
                )
            {
                break;
            }
            self.at += 1;
        }
        let body_end = self.original(self.at);
        let expected = if kind == MethodKind::Procedure {
            K::EndProcedure
        } else {
            K::EndFunction
        };
        let paired_end = self
            .conditions
            .iter()
            .find(|group| {
                group.branches.len() > 1
                    && group.branches.iter().any(|b| b.start == self.at)
                    && group.branches.iter().all(|b| {
                        b.len() == 1
                            && matches!(
                                self.kind(b.start),
                                Some(T::Keyword(K::EndProcedure | K::EndFunction))
                            )
                    })
            })
            .and_then(|group| group.branches.last().map(|b| b.end));
        let line_end = if self.kind(self.at) == Some(T::Keyword(expected))
            || alternate_header
                && matches!(
                    self.kind(self.at),
                    Some(T::Keyword(K::EndProcedure | K::EndFunction))
                ) {
            let end = self.position(paired_end.map_or(self.at, |end| end - 1)).0;
            self.at = paired_end.unwrap_or(self.at + 1);
            end
        } else {
            self.error(
                declaration,
                "Method missing a matching EndProcedure or EndFunction",
            );
            if matches!(
                self.kind(self.at),
                Some(T::Keyword(K::EndProcedure | K::EndFunction))
            ) {
                let end = self.position(self.at).0;
                self.at += 1;
                end
            } else if self.at == self.active.len() {
                u32::try_from(self.index.line_count()).unwrap_or(u32::MAX)
            } else {
                self.position(self.at)
                    .0
                    .saturating_sub(1)
                    .max(self.position(declaration).0)
            }
        };
        let normalized = normalized_tokens(self.text, self.lexed, body_start..body_end);
        let signature = self.active[begin..header_end]
            .iter()
            .filter(|i| {
                let at = self.active.binary_search(i).unwrap_or(0);
                self.first_header_branch(begin, header_end, at)
            })
            .map(|i| {
                let token = &self.lexed.tokens[*i];

                match token.kind {
                    T::Keyword(keyword) => keyword.signature_text().into(),
                    _ => normalize(self.text, token),
                }
            })
            .collect::<Vec<_>>();
        let extension_hook = annotations.iter().any(|a| {
            matches!(
                name::fold(&a.name).as_str(),
                "перед"
                    | "before"
                    | "после"
                    | "after"
                    | "вместо"
                    | "around"
                    | "изменениеиконтроль"
                    | "changeandvalidate"
            )
        });
        let regions = self
            .regions
            .get(&self.original(declaration_start))
            .cloned()
            .unwrap_or_default();
        let visibility = visibility(&regions);
        let context = method_context(&annotations);
        let (calls_proceed, complexity, loops) = body_facts(
            self.text,
            self.lexed,
            &self.index,
            body_start..body_end,
            &method_name,
        );
        self.output.methods.push(MethodSyntax {
            method: Method {
                name: method_name,
                kind,
                export,
                is_async,
                line_start: self.position(begin).0,
                line_end,
                name_line,
                name_col,
                header_end_line: self.position(header_end.saturating_sub(1)).0,
                compilation_branches: self
                    .conditions
                    .iter()
                    .filter_map(|group| {
                        group
                            .branches
                            .iter()
                            .position(|branch| branch.contains(&declaration))
                            .map(|branch| {
                                (
                                    self.index
                                        .position(self.lexed.tokens[group.closing].start)
                                        .unwrap_or((1, 0))
                                        .0,
                                    branch as u32,
                                )
                            })
                    })
                    .collect(),
                params,
                parameters,
                regions,
                visibility,
                context,
                calls_proceed,
                complexity,
                loops,
                annotations,
                extension_hook,
                body_hash: digest(&normalized),
                signature_hash: digest(&signature),
                body_sketch: body_sketch(&normalized),
                module_vars_used: Vec::new(),
            },
            body: body_start..body_end,
        });
    }
}

fn normalize(text: &str, token: &Token) -> String {
    match token.kind {
        T::Ident | T::Keyword(_) => name::fold(token.text(text)),
        T::Preprocessor(_) => name::fold(
            &token
                .text(text)
                .split_once("//")
                .map_or(token.text(text), |(directive, _)| directive)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        ),

        _ => token.text(text).replace("\r\n", "\n").replace('\r', "\n"),
    }
}

/// Normalized significant tokens, excluding deleted code, comments and region boundaries.
pub fn normalized_tokens(text: &str, lexed: &LexOutput, range: Range<usize>) -> Vec<String> {
    lexed
        .tokens
        .get(range)
        .unwrap_or(&[])
        .iter()
        .filter(|t| {
            !lexed.is_deleted(t)
                && !matches!(
                    t.kind,
                    T::Comment
                        | T::Preprocessor(
                            Directive::Region
                                | Directive::EndRegion
                                | Directive::Delete
                                | Directive::EndDelete
                        )
                )
        })
        .map(|t| normalize(text, t))
        .collect()
}

fn digest(tokens: &[String]) -> String {
    hash::sha256_hex(&tokens.iter().map(String::as_str).collect::<Vec<_>>())
}

fn body_sketch(tokens: &[String]) -> Vec<u32> {
    let hashes = tokens
        .windows(3)
        .map(|triple| {
            let bytes = Sha256::digest(triple.join("\n").as_bytes());
            u64::from_be_bytes([
                bytes[24], bytes[25], bytes[26], bytes[27], bytes[28], bytes[29], bytes[30], bytes[31],
            ])
        })
        .collect::<Vec<_>>();
    sketch::build(&hashes)
}

fn module_vars_used(text: &str, lexed: &LexOutput, method: &MethodSyntax, vars: &[ModuleVar]) -> Vec<String> {
    let tokens = lexed.tokens[method.body.clone()]
        .iter()
        .filter(|t| !lexed.is_deleted(t) && !matches!(t.kind, T::Comment | T::Preprocessor(_)))
        .collect::<Vec<_>>();
    let mut shadowed: BTreeSet<String> = method.params.iter().map(|p| name::fold(p)).collect();
    let mut declaring = false;
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            T::Keyword(K::Var) if index == 0 || tokens[index - 1].kind != T::Punct(P::Dot) => {
                declaring = true;
            }
            T::Punct(P::Semicolon) => declaring = false,
            T::Ident if declaring => {
                shadowed.insert(name::fold(token.text(text)));
            }
            _ => {}
        }
    }
    let used: BTreeSet<String> = tokens
        .iter()
        .enumerate()
        .filter(|(i, token)| {
            token.kind == T::Ident
                && (*i == 0 || !matches!(tokens[*i - 1].kind, T::Punct(P::Dot) | T::Keyword(K::New)))
        })
        .map(|(_, token)| name::fold(token.text(text)))
        .collect();
    vars.iter()
        .filter(|var| {
            let folded = name::fold(&var.name);
            used.contains(&folded) && !shadowed.contains(&folded)
        })
        .map(|var| var.name.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Chains use the original tokens. Conditional branches do not affect region nesting.
fn region_stacks(text: &str, lexed: &LexOutput) -> (BTreeMap<usize, Vec<String>>, Vec<SyntaxError>) {
    let mut stack: Vec<(Option<String>, &Token)> = Vec::new();
    let mut regions = BTreeMap::new();
    let mut errors = Vec::new();
    let positions = LineIndex::new(text);
    let error = |token: &Token| {
        let (line, col) = token.position(&positions).unwrap_or((1, 0));
        SyntaxError {
            offset: token.start,
            line,
            col,
            message: "unmatched region".into(),
        }
    };
    for (at, token) in lexed.tokens.iter().enumerate() {
        if matches!(
            token.kind,
            T::Annotation | T::Keyword(K::Async | K::Procedure | K::Function)
        ) {
            regions.insert(at, stack.iter().filter_map(|(name, _)| name.clone()).collect());
        }
        if lexed.is_deleted(token) {
            continue;
        }
        match token.kind {
            T::Preprocessor(Directive::Region) => {
                let directive = token.text(text).strip_prefix('#').unwrap_or(token.text(text));
                let name = directive
                    .split_once("//")
                    .map_or(directive, |(head, _)| head)
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("");
                let name: String = name.nfc().take_while(|c| name::identifier_continue(*c)).collect();
                if name.chars().next().is_some_and(name::identifier_start) {
                    stack.push((Some(name), token));
                } else {
                    let mut invalid = error(token);
                    invalid.message = "Expected a region name".into();
                    errors.push(invalid);
                    // Reserve a stack slot for a malformed pair without creating a region name.
                    stack.push((None, token));
                }
            }
            T::Preprocessor(Directive::EndRegion) if stack.pop().is_none() => {
                errors.push(error(token));
            }
            _ => {}
        }
    }
    errors.extend(stack.into_iter().map(|(_, token)| error(token)));
    (regions, errors)
}

fn visibility(regions: &[String]) -> Visibility {
    for region in regions {
        match name::fold(region).as_str() {
            "программныйинтерфейс" | "public" => return Visibility::Public,
            "служебныйпрограммныйинтерфейс" | "internal" => {
                return Visibility::Internal;
            }
            "служебныепроцедурыифункции" | "private" => return Visibility::Private,
            _ => {}
        }
    }
    if regions.is_empty() {
        Visibility::None
    } else {
        Visibility::Other
    }
}

fn method_context(annotations: &[Annotation]) -> MethodContext {
    annotations
        .iter()
        .find_map(|annotation| {
            Some(match name::fold(&annotation.name).as_str() {
                "насервере" | "atserver" => MethodContext::Server,
                "насерверебезконтекста" | "atservernocontext" => {
                    MethodContext::ServerNoContext
                }
                "наклиенте" | "atclient" => MethodContext::Client,
                "наклиентенасервере" | "atclientatserver" => MethodContext::ClientAtServer,
                "наклиентенасерверебезконтекста" | "atclientatservernocontext" => {
                    MethodContext::ClientAtServerNoContext
                }
                _ => return None,
            })
        })
        .unwrap_or_default()
}

fn body_facts(
    text: &str,
    lexed: &LexOutput,
    positions: &LineIndex,
    body: Range<usize>,
    method: &str,
) -> (bool, u32, Vec<Span>) {
    let tokens: Vec<_> = lexed.tokens[body.clone()]
        .iter()
        .filter(|t| {
            !lexed.is_deleted(t) && !matches!(t.kind, T::Comment | T::Preprocessor(_) | T::Annotation)
        })
        .collect();
    let mut complexity = 1;
    let mut calls_proceed = false;
    for (at, token) in tokens.iter().enumerate() {
        if at > 0 && tokens[at - 1].kind == T::Punct(P::Dot) {
            continue;
        }
        match token.kind {
            T::Keyword(K::If | K::ElsIf | K::Else | K::Except | K::Goto | K::And | K::Or) => complexity += 1,
            T::Keyword(K::For | K::While) => {
                complexity += 1;
            }
            T::Punct(P::Question) if tokens.get(at + 1).is_some_and(|t| t.kind == T::Punct(P::LParen)) => {
                complexity += 1
            }
            T::Ident
                if tokens.get(at + 1).is_some_and(|t| t.kind == T::Punct(P::LParen))
                    && (at == 0 || tokens[at - 1].kind != T::Keyword(K::New)) =>
            {
                let value = token.text(text);
                if name::eq(value, method) {
                    complexity += 1;
                }
                if matches!(name::fold(value).as_str(), "продолжитьвызов" | "proceedwithcall")
                {
                    calls_proceed = true;
                }
            }
            _ => {}
        }
    }
    (calls_proceed, complexity, loop_spans(lexed, positions, body))
}

// At equal depth, merge possible starts at each level. Future endings depend only on depth, so there is no need to
// track combinations across levels.
type LoopStates = BTreeMap<(usize, bool), Vec<BTreeSet<usize>>>;

fn merge_loop_states(target: &mut LoopStates, source: &LoopStates) {
    for (key, stack) in source {
        if let Some(existing) = target.get_mut(key) {
            for (level, starts) in existing.iter_mut().zip(stack) {
                level.extend(starts);
            }
        } else {
            target.insert(*key, stack.clone());
        }
    }
}

fn loop_spans(lexed: &LexOutput, positions: &LineIndex, body: Range<usize>) -> Vec<Span> {
    let mut state = crate::branches::BranchState::new(BTreeMap::from([((0, false), Vec::new())]));
    let mut loops = BTreeSet::new();
    for at in body {
        let token = &lexed.tokens[at];
        if lexed.is_deleted(token) || matches!(token.kind, T::Comment | T::Annotation) {
            continue;
        }
        if let T::Preprocessor(directive) = token.kind {
            state.directive(directive, merge_loop_states);
            continue;
        }
        if !matches!(
            token.kind,
            T::Keyword(K::For | K::While | K::Do | K::EndDo) | T::Punct(P::Dot)
        ) && state.current.keys().all(|(_, after_dot)| !after_dot)
        {
            continue;
        }
        let mut next = BTreeMap::new();
        for ((_, after_dot), mut stack) in std::mem::take(&mut state.current) {
            match token.kind {
                T::Keyword(K::For | K::While) if !after_dot => {
                    stack.push(BTreeSet::from([at]));
                }
                T::Keyword(K::Do) if !after_dot => {
                    if let Some(starts) = stack.last_mut() {
                        // For waits for Do in its branch. While starts with a condition.
                        *starts = starts
                            .iter()
                            .map(|&start| {
                                if lexed.tokens[start].kind == T::Keyword(K::For) {
                                    at
                                } else {
                                    start
                                }
                            })
                            .collect();
                    }
                }
                T::Keyword(K::EndDo) if !after_dot => {
                    if let Some(starts) = stack.pop() {
                        for start in starts {
                            if lexed.tokens[start].kind == T::Keyword(K::For) {
                                continue;
                            }
                            let (start_line, start_col) =
                                lexed.tokens[start].position(positions).unwrap_or((1, 0));
                            let (end_line, end_col) = positions.position(token.end).unwrap_or((1, 0));
                            loops.insert(Span {
                                start_line,
                                start_col,
                                end_line,
                                end_col,
                            });
                        }
                    }
                }
                _ => {}
            }
            merge_loop_states(
                &mut next,
                &BTreeMap::from([((stack.len(), token.kind == T::Punct(P::Dot)), stack)]),
            );
        }
        state.current = next;
    }
    loops.into_iter().collect()
}

/// Extract structure without evaluating preprocessor conditions. Skip deleted ranges.
pub fn parse_module(text: &str, lexed: &LexOutput) -> ModuleSyntax {
    let (active, conditions) = active_tokens(lexed);
    let (regions, region_errors) = region_stacks(text, lexed);
    let mut parser = Parser {
        text,
        lexed,
        index: LineIndex::new(text),
        at: 0,
        output: ModuleSyntax::default(),
        active,
        conditions,
        regions,
    };
    parser.output.errors.extend(region_errors);
    let mut annotations = Vec::new();
    let mut declaration_start = None;
    let mut body_break = true;
    while let Some(kind) = parser.kind(parser.at) {
        match kind {
            T::Annotation => {
                declaration_start.get_or_insert(parser.at);
                if let Some(annotation) = parser.token(parser.at).and_then(|t| t.annotation(text)) {
                    annotations.push(annotation);
                }
                parser.at += 1;
            }
            T::Keyword(K::Procedure | K::Function | K::Async) if !parser.after_dot(parser.at) => {
                let start = declaration_start.take().unwrap_or(parser.at);
                parser.method(std::mem::take(&mut annotations), start);
                body_break = true;
            }
            T::Keyword(K::Var) if parser.output.methods.is_empty() && !parser.after_dot(parser.at) => {
                let vars = parser.vars();
                parser.output.module_vars.extend(vars);
                annotations.clear();
                declaration_start = None;
                body_break = true;
            }
            _ => {
                if !parser.after_dot(parser.at)
                    && matches!(kind, T::Keyword(K::EndProcedure | K::EndFunction))
                {
                    parser.error(parser.at, "Method end without a declaration");
                }
                annotations.clear();
                let start = parser.original(parser.at);
                parser.at += 1;
                let end = start + 1;
                if let Some(last) = parser.output.body_ranges.last_mut().filter(|_| !body_break) {
                    last.end = end;
                } else {
                    parser.output.body_ranges.push(start..end);
                }
                body_break = false;
            }
        }
    }
    parser.output.body = parser
        .output
        .body_ranges
        .first()
        .zip(parser.output.body_ranges.last())
        .map(|(first, last)| first.start..last.end);
    for method in &mut parser.output.methods {
        method.method.module_vars_used = module_vars_used(text, lexed, method, &parser.output.module_vars);
    }
    parser.output
}

/// Build a module from EDT metadata and parsed source. Parse results retain any errors.
pub fn build_module(
    file: &ModuleFile,
    object: &MdObject,
    project: &Project,
    text: &str,
    _lexed: &LexOutput,
    syntax: &ModuleSyntax,
) -> Module {
    let owner = file.key.owner().to_owned();
    let name = if file.kind == ModuleKind::CommonModule {
        object.name.clone()
    } else {
        file.part
            .as_ref()
            .map_or_else(|| owner.clone(), |part| format!("{owner}/{part}"))
    };
    Module {
        key: file.key.clone(),
        project: project.name.clone(),
        role: project.role.clone(),
        kind: file.kind.clone(),
        owner,
        part: file.part.clone(),
        name,
        path: file.path.clone(),
        uuid: (!object.uuid.is_empty()).then(|| object.uuid.clone()),
        belonging: object.belonging.clone(),
        common: object.common.clone(),
        lines: u32::try_from(LineIndex::new(text).line_count()).unwrap_or(u32::MAX),
        methods: syntax.methods.iter().map(|m| m.method.clone()).collect(),
        module_vars: syntax.module_vars.clone(),
        has_body: syntax.body.is_some(),
        data_objects: Vec::new(),
    }
}
