use crate::{
    Keyword as K, LexOutput, ModuleSyntax, Punct as P, Token, TokenKind as T, build_module, lex,
    parse_module, tables,
};
use bsla_core::{mask::Mask, pos::LineIndex, *};
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    path::Path,
};
use unicode_normalization::UnicodeNormalization;

struct Parsed {
    implicit_names: Vec<String>,
    module: Module,
    text: String,
    lexed: LexOutput,
    syntax: ModuleSyntax,
}

fn empty() -> OwnExtraction {
    OwnExtraction {
        modules: vec![],
        edges: vec![],
        unresolved: vec![],
        unparsed: vec![],
        rejected: vec![],
        unbound_calls: vec![],
        literal_sites: vec![],
        unclassified_receivers: 0,
        ..Default::default()
    }
}

/// Parse a revision locally. If a file fails, keep extracting references from the others.
pub fn extract(root: &Path, model: &ProjectModel, settings: &Settings) -> OwnExtraction {
    let jobs: Vec<_> = model
        .objects
        .iter()
        .flat_map(|object| object.module_files.iter().map(move |file| (object, file)))
        .collect();
    let loaded: Vec<_> = jobs
        .par_iter()
        .map(|(object, file)| {
            let project = model
                .projects
                .iter()
                .find(|p| p.name == object.project)
                .ok_or_else(|| UnparsedFile {
                    file: file.path.clone(),
                    line: None,
                    reason: "Module project missing from the model".into(),
                })?;
            let text = fs::read_text(root.join(&file.path)).map_err(|error| UnparsedFile {
                file: file.path.clone(),
                line: None,
                reason: error.downcast_ref::<std::io::Error>().map_or_else(
                    || "Invalid UTF-8 text".into(),
                    |e| match e.kind() {
                        std::io::ErrorKind::NotFound => "Module file not found".into(),
                        std::io::ErrorKind::PermissionDenied => "Access denied to module file".into(),
                        _ => "Could not read module file".into(),
                    },
                ),
            })?;
            let lexed = lex(&text);
            let syntax = parse_module(&text, &lexed);
            let module = build_module(file, object, project, &text, &lexed, &syntax);
            Ok(Parsed {
                implicit_names: file.implicit_names.clone(),
                module,
                text,
                lexed,
                syntax,
            })
        })
        .collect();
    let mut result = empty();
    result.unparsed = model.unparsed.clone();
    let mut parsed = Vec::new();
    for item in loaded {
        match item {
            Ok(item) => {
                for error in &item.lexed.errors {
                    result.unparsed.push(UnparsedFile {
                        file: item.module.path.clone(),
                        line: Some(error.line),
                        reason: error.message.clone(),
                    });
                }
                for error in &item.syntax.errors {
                    result.unparsed.push(UnparsedFile {
                        file: item.module.path.clone(),
                        line: Some(error.line),
                        reason: error.message.clone(),
                    });
                }
                parsed.push(item);
            }
            Err(error) => result.unparsed.push(error),
        }
    }
    parsed.sort_by(|a, b| a.module.key.cmp(&b.module.key));
    // EDT supplies names and ownership even when the source is unavailable.
    let mut modules: Vec<_> = parsed.iter().map(|item| item.module.clone()).collect();
    let read_keys: BTreeSet<_> = modules.iter().map(|m| m.key.clone()).collect();
    let empty_lexed = lex("");
    for (object, file) in &jobs {
        if !read_keys.contains(&file.key) {
            if let Some(project) = model.projects.iter().find(|p| p.name == object.project) {
                modules.push(build_module(
                    file,
                    object,
                    project,
                    "",
                    &empty_lexed,
                    &ModuleSyntax::default(),
                ));
            }
        }
    }
    modules.sort_by(|a, b| a.key.cmp(&b.key));
    let index = Index::new(&modules);
    let parts: Vec<_> = parsed
        .par_iter()
        .map(|item| scan(item, &index, settings))
        .collect();
    let mut pending = BTreeMap::new();
    let mut data_objects = BTreeMap::new();
    for ((part, sites, objects), item) in parts.into_iter().zip(&parsed) {
        data_objects.insert(item.module.key.clone(), objects);
        result.edges.extend(part.edges);
        result.unresolved.extend(part.unresolved);
        result.rejected.extend(part.rejected);
        result.unbound_calls.extend(part.unbound_calls);
        result.unqualified_calls.extend(part.unqualified_calls);
        result.literal_sites.extend(part.literal_sites);
        for candidate in sites {
            let position = (
                candidate.file.clone(),
                candidate.method_line,
                candidate.method_col,
            );
            pending.entry(position).or_insert(candidate);
        }
    }
    // External name resolution includes forms and is independent of file order.
    let confirmed: BTreeSet<_> = result
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Call && e.form == CallForm::CommonModule)
        .filter_map(|e| match &e.to {
            Target::External { module, .. } => Some(name::fold(module)),
            _ => None,
        })
        .collect();
    for candidate in pending.into_values() {
        if let Target::External { module, .. } = &candidate.to {
            if confirmed.contains(&name::fold(module)) {
                result.edges.push(candidate);
            } else if candidate.kind == EdgeKind::Call {
                result.unclassified_receivers += 1;
            }
        }
    }
    for reference in &model.metadata_refs {
        let project = model
            .projects
            .iter()
            .filter(|p| p.name == "." || reference.file.starts_with(&format!("{}/", p.name)))
            .max_by_key(|p| (p.name != ".", p.name.split('/').count(), &p.name));
        if let Some(project) = project {
            let handler = reference
                .handler
                .strip_prefix("CommonModule.")
                .unwrap_or(&reference.handler);
            if let Some((module, method)) = handler.split_once('.') {
                if let Some(to) = index.named(&project.name, module, method, true, false) {
                    result.edges.push(Edge {
                        kind: EdgeKind::Metadata,
                        form: if reference.object.starts_with("EventSubscription.") {
                            CallForm::EventSubscription
                        } else if reference.object.starts_with("ScheduledJob.") {
                            CallForm::ScheduledJob
                        } else {
                            CallForm::OtherMetadata
                        },
                        source: EdgeSource::Own,
                        from_module: None,
                        from_method: None,
                        from_object: Some(reference.object.clone()),
                        to,
                        file: reference.file.clone(),
                        line: reference.line,
                        col: 0,
                        method_line: reference.line,
                        method_col: 0,
                        method_end_col: 0,
                    });
                }
            }
        }
    }
    for module in &mut modules {
        module.data_objects = data_objects.remove(&module.key).unwrap_or_default();
    }
    result.modules = modules;

    result.normalize();
    result.edges.dedup();
    result.unparsed.dedup();
    result.rejected.dedup();
    result.unbound_calls.dedup();
    result.unqualified_calls.dedup();
    result.literal_sites.dedup();
    result
}

struct Index<'a> {
    modules: &'a [Module],
    common: BTreeMap<String, Vec<usize>>,
    managers: BTreeMap<String, Vec<usize>>,
    methods: Vec<BTreeMap<String, Vec<&'a Method>>>,
    globals: BTreeMap<String, Vec<usize>>,
}
impl<'a> Index<'a> {
    fn new(modules: &'a [Module]) -> Self {
        let mut value = Self {
            modules,
            common: BTreeMap::new(),
            managers: BTreeMap::new(),
            methods: vec![],
            globals: BTreeMap::new(),
        };
        for (i, module) in modules.iter().enumerate() {
            if module.kind == ModuleKind::CommonModule {
                value.common.entry(name::fold(&module.name)).or_default().push(i);
                if module.common.as_ref().is_some_and(|p| p.global) {
                    for method in module.methods.iter().filter(|m| !m.extension_hook) {
                        value.globals.entry(name::fold(&method.name)).or_default().push(i);
                    }
                }
            }
            if module.kind == ModuleKind::ManagerModule {
                value
                    .managers
                    .entry(name::fold(&module.owner))
                    .or_default()
                    .push(i);
            }
            let mut methods: BTreeMap<String, Vec<&Method>> = BTreeMap::new();
            for method in module.methods.iter().filter(|m| !m.extension_hook) {
                methods.entry(name::fold(&method.name)).or_default().push(method);
            }
            value.methods.push(methods);
        }
        value
    }
    fn candidates(&self, project: &str, name: &str, manager: bool) -> Vec<usize> {
        let mut candidates = if manager { &self.managers } else { &self.common }
            .get(&name::fold(name))
            .cloned()
            .unwrap_or_default();
        candidates.retain(|i| {
            self.modules[*i].project == project || self.modules[*i].role == ProjectRole::Production
        });
        candidates.sort_by_key(|i| (self.modules[*i].project != project, &self.modules[*i].key));
        candidates
    }
    fn find(&self, project: &str, name: &str, manager: bool) -> Option<usize> {
        self.candidates(project, name, manager).into_iter().next()
    }
    fn find_method(
        &self,
        project: &str,
        name: &str,
        manager: bool,
        method: &str,
        export: bool,
    ) -> Option<usize> {
        self.candidates(project, name, manager)
            .into_iter()
            .find(|i| self.target(*i, method, export).is_some())
            .or_else(|| self.find(project, name, manager))
    }
    fn target(&self, i: usize, method: &str, export: bool) -> Option<Target> {
        let method = self.methods[i]
            .get(&name::fold(method))?
            .iter()
            .find(|m| !export || m.export)?;
        Some(Target::Internal {
            module: self.modules[i].key.clone(),
            method: method.name.clone(),
        })
    }
    fn named(
        &self,
        project: &str,
        module: &str,
        method: &str,
        external: bool,
        export: bool,
    ) -> Option<Target> {
        match self.find_method(project, module, false, method, export) {
            Some(i) => self.target(i, method, export).or_else(|| {
                (external && self.modules[i].belonging == Belonging::Adopted).then(|| Target::External {
                    module: self.modules[i].name.clone(),
                    method: method.into(),
                })
            }),
            None => external.then(|| Target::External {
                module: module.into(),
                method: method.into(),
            }),
        }
    }
    fn internal(&self, current: &Module, method: &str, global: bool) -> Option<(CallForm, Target)> {
        let i = self
            .modules
            .binary_search_by_key(&&current.key, |m| &m.key)
            .ok()?;
        if let Some(declaration) = self.modules[i].methods.iter().find(|m| name::eq(&m.name, method)) {
            return Some((
                CallForm::Internal,
                Target::Internal {
                    module: current.key.clone(),
                    method: declaration.name.clone(),
                },
            ));
        }
        if global {
            let candidates = self.globals.get(&name::fold(method))?;
            let selected = candidates
                .iter()
                .copied()
                .filter(|i| {
                    (self.modules[*i].project == current.project
                        || self.modules[*i].role == ProjectRole::Production)
                        && self.target(*i, method, true).is_some()
                })
                .min_by_key(|i| (self.modules[*i].project != current.project, &self.modules[*i].key));
            if let Some(i) = selected {
                if let Some(target) = self.target(i, method, true) {
                    return Some((CallForm::GlobalUnqualified, target));
                }
            }
        }
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn edge(
    module: &Module,
    from_method: Option<String>,
    positions: &LineIndex,
    start: &Token,
    method: &Token,
    kind: EdgeKind,
    form: CallForm,
    to: Target,
) -> Edge {
    let (line, col) = start.position(positions).unwrap_or((1, 0));
    let (method_line, method_col) = method.position(positions).unwrap_or((1, 0));
    let method_end_col = positions.position(method.end).map_or(method_col, |(_, col)| col);
    Edge {
        kind,
        form,
        source: EdgeSource::Own,
        from_module: Some(module.key.clone()),
        from_method,
        from_object: None,
        to,
        file: module.path.clone(),
        line,
        col,
        method_line,
        method_col,
        method_end_col,
    }
}

fn name_token(token: &Token) -> bool {
    matches!(token.kind, T::Ident | T::Keyword(_))
}
fn statement_start(tokens: &[&Token], at: usize) -> bool {
    at == 0
        || matches!(
            tokens[at - 1].kind,
            T::Punct(P::Semicolon) | T::Label | T::Keyword(K::Then | K::Else | K::Do | K::Try | K::Except)
        )
}

fn statement_end(tokens: &[&Token], at: usize, lexed: &LexOutput) -> bool {
    if at > 0
        && tokens.get(at).is_some_and(|next| {
            let begin = tokens[at - 1].end;
            let start = lexed.tokens.partition_point(|t| t.start < begin);
            lexed.tokens[start..]
                .iter()
                .take_while(|t| t.start < next.start)
                .any(|t| matches!(t.kind, T::Preprocessor(_)))
        })
    {
        return true;
    }

    tokens.get(at).is_none_or(|t| {
        matches!(
            t.kind,
            T::Punct(P::Semicolon)
                | T::Preprocessor(_)
                | T::Keyword(
                    K::ElsIf
                        | K::EndIf
                        | K::EndDo
                        | K::EndTry
                        | K::Else
                        | K::Except
                        | K::EndProcedure
                        | K::EndFunction
                )
        )
    })
}

fn property_assignment(tokens: &[&Token], literal: usize, lexed: &LexOutput) -> bool {
    if literal < 4 || !statement_end(tokens, literal + 1, lexed) {
        return false;
    }
    let mut start = literal - 2;
    if !name_token(tokens[start]) {
        return false;
    }
    while start >= 2 && tokens[start - 1].kind == T::Punct(P::Dot) && name_token(tokens[start - 2]) {
        start -= 2;
    }
    statement_start(tokens, start)
}

fn assigned_accessor<'a>(
    tokens: &[&'a Token],
    at: usize,
    close: usize,
    lexed: &LexOutput,
) -> Option<&'a Token> {
    let (mut begin, mut end) = (at, close + 1);
    while begin > 0
        && tokens[begin - 1].kind == T::Punct(P::LParen)
        && tokens.get(end).is_some_and(|t| t.kind == T::Punct(P::RParen))
    {
        begin -= 1;
        end += 1;
    }
    if begin >= 2
        && tokens[begin - 1].kind == T::Punct(P::Equal)
        && tokens[begin - 2].kind == T::Ident
        && statement_start(tokens, begin - 2)
        && statement_end(tokens, end, lexed)
    {
        Some(tokens[begin - 2])
    } else {
        None
    }
}

fn qualified_name(value: &str) -> Option<(&str, &str)> {
    let (module, method) = value.split_once('.')?;
    (crate::lexer::is_identifier(module) && crate::lexer::is_identifier(method)).then_some((module, method))
}
fn local_names(text: &str, tokens: &[&Token], params: &[String], module: &Module) -> BTreeSet<String> {
    let vars: BTreeSet<_> = module.module_vars.iter().map(|v| name::fold(&v.name)).collect();
    let mut names: BTreeSet<_> = params.iter().map(|p| name::fold(p)).collect();
    let mut declaring = false;
    for (i, token) in tokens.iter().enumerate() {
        if token.kind == T::Keyword(K::Var) && (i == 0 || tokens[i - 1].kind != T::Punct(P::Dot)) {
            declaring = true;
            continue;
        }
        if token.kind == T::Punct(P::Semicolon) {
            declaring = false;
        }
        if token.kind != T::Ident {
            continue;
        }
        let loop_var = i > 0
            && (tokens[i - 1].kind == T::Keyword(K::For)
                || (i > 1
                    && tokens[i - 1].kind == T::Keyword(K::Each)
                    && tokens[i - 2].kind == T::Keyword(K::For)));
        let assignment =
            statement_start(tokens, i) && tokens.get(i + 1).is_some_and(|t| t.kind == T::Punct(P::Equal));
        let value = name::fold(token.text(text));
        if declaring || (loop_var || assignment) && !vars.contains(&value) {
            names.insert(value);
        }
    }
    names
}

fn string(text: &str, token: &Token) -> Option<String> {
    if token.kind != T::String {
        return None;
    }
    let value = token.text(text);
    if value.contains(['\n', '\r']) {
        return None;
    }
    Some(value.strip_prefix('"')?.strip_suffix('"')?.replace("\"\"", "\""))
}

fn arguments(tokens: &[&Token], open: usize) -> (Vec<Range<usize>>, usize) {
    let mut depth = 0usize;
    let mut begin = open + 1;
    let mut args = Vec::new();
    for (i, token) in tokens.iter().enumerate().skip(open + 1) {
        match token.kind {
            T::Punct(P::RParen) if depth == 0 => {
                args.push(begin..i);
                return (args, i);
            }
            T::Punct(P::Comma) if depth == 0 => {
                args.push(begin..i);
                begin = i + 1;
            }
            T::Punct(P::LParen | P::LBracket) => depth += 1,
            T::Punct(P::RParen | P::RBracket) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    (args, tokens.len())
}

struct Scope<'a, 'b> {
    item: &'a Parsed,
    index: &'a Index<'a>,
    settings: &'a Settings,
    positions: &'a LineIndex,
    tokens: Vec<&'a Token>,
    from_method: Option<String>,
    locals: BTreeSet<String>,
    dynamic: BTreeSet<String>,
    output: &'b mut OwnExtraction,
    pending: &'b mut BTreeSet<Edge>,
    unresolved_sites: &'b mut BTreeSet<usize>,
}
impl Scope<'_, '_> {
    fn implicit(&self, receiver: &str) -> bool {
        self.item.implicit_names.iter().any(|n| name::eq(n, receiver))
    }
    fn shadow_reason(&self, receiver: &str) -> Option<RejectReason> {
        let folded = name::fold(receiver);
        if self.dynamic.contains(&folded) {
            Some(RejectReason::DynamicAccessor)
        } else if self.locals.contains(&folded) {
            Some(RejectReason::LocalName)
        } else if self
            .item
            .module
            .module_vars
            .iter()
            .any(|v| name::eq(&v.name, receiver))
        {
            Some(RejectReason::ModuleVar)
        } else {
            None
        }
    }
    fn reject(&mut self, receiver: &str, method: &Token, reason: RejectReason) {
        let (method_line, method_col) = method.position(self.positions).unwrap_or((1, 0));
        self.output.rejected.push(RejectedCandidate {
            file: self.item.module.path.clone(),
            method_line,
            method_col,
            receiver: receiver.into(),
            method: method.text(&self.item.text).into(),
            reason,
        });
    }
    fn add(&mut self, start: &Token, method: &Token, kind: EdgeKind, form: CallForm, to: Target) {
        self.output.edges.push(edge(
            &self.item.module,
            self.from_method.clone(),
            self.positions,
            start,
            method,
            kind,
            form,
            to,
        ));
    }
    fn by_name(&mut self, token: &Token, form: CallForm, value: &str, external: bool) -> bool {
        if let Some((module, method)) = qualified_name(value) {
            let known = self
                .index
                .find(&self.item.module.project, module, false)
                .is_some();
            if !known && (!external || tables::platform(module) || self.implicit(module)) {
                return false;
            }
            if let Some(to) = self
                .index
                .named(&self.item.module.project, module, method, external, !external)
            {
                if known
                    || self
                        .settings
                        .external
                        .modules
                        .iter()
                        .any(|m| Mask::new(m).matches(module))
                {
                    self.add(token, token, EdgeKind::ByName, form, to);
                } else {
                    self.pending.insert(edge(
                        &self.item.module,
                        self.from_method.clone(),
                        self.positions,
                        token,
                        token,
                        EdgeKind::ByName,
                        form,
                        to,
                    ));
                }
                return true;
            }
        }
        false
    }
    fn run(&mut self) {
        let text = &self.item.text;
        let tokens = self.tokens.clone();
        let mut special_literals = BTreeSet::new();
        for (at, token) in tokens.iter().enumerate() {
            // Resolve property references even when a property name matches a keyword.
            if token.kind == T::String
                && at >= 4
                && tokens[at - 1].kind == T::Punct(P::Equal)
                && tokens[at - 3].kind == T::Punct(P::Dot)
                && property_assignment(&tokens, at, &self.item.lexed)
                && self
                    .settings
                    .by_name
                    .properties
                    .iter()
                    .any(|p| name::eq(p, tokens[at - 2].text(text)))
            {
                if let Some(value) = string(text, token) {
                    self.by_name(token, CallForm::NameProperty, &value, true);
                    special_literals.insert(at);
                }
            }
            if matches!(token.kind, T::Keyword(K::AddHandler | K::RemoveHandler)) {
                let comma = (at + 1..tokens.len())
                    .take_while(|i| !statement_end(&tokens, *i, &self.item.lexed))
                    .find(|i| tokens[*i].kind == T::Punct(P::Comma));
                if let Some(begin) = comma.map(|i| i + 1).filter(|i| *i < tokens.len()) {
                    let first = tokens[begin];
                    let qualified = tokens.get(begin + 1).is_some_and(|t| t.kind == T::Punct(P::Dot));
                    let handler = if qualified {
                        tokens.get(begin + 2).copied()
                    } else {
                        Some(first)
                    };
                    if let Some(handler) = handler.filter(|t| t.kind == T::Ident) {
                        let end = begin + if qualified { 3 } else { 1 };
                        let to = if !statement_end(&tokens, end, &self.item.lexed) {
                            None
                        } else if qualified
                            && self.shadow_reason(first.text(text)).is_none()
                            && !self.implicit(first.text(text))
                        {
                            self.index.named(
                                &self.item.module.project,
                                first.text(text),
                                handler.text(text),
                                false,
                                false,
                            )
                        } else if !qualified {
                            self.index
                                .internal(&self.item.module, handler.text(text), false)
                                .map(|(_, to)| to)
                        } else {
                            None
                        };
                        if let Some(to) = to {
                            self.add(first, handler, EdgeKind::ByName, CallForm::NameArgument, to);
                        }
                    }
                }
            }
            if !name_token(token) || at > 0 && tokens[at - 1].kind == T::Punct(P::Dot) {
                continue;
            }
            let is_new = at > 0 && tokens[at - 1].kind == T::Keyword(K::New);
            let mut names = vec![at];
            let mut cursor = at + 1;
            while tokens.get(cursor).is_some_and(|t| t.kind == T::Punct(P::Dot))
                && tokens.get(cursor + 1).is_some_and(|t| name_token(t))
            {
                names.push(cursor + 1);
                cursor += 2;
            }
            if !tokens.get(cursor).is_some_and(|t| t.kind == T::Punct(P::LParen)) {
                continue;
            }
            let (args, close) = arguments(&tokens, cursor);
            let full = names
                .iter()
                .map(|i| tokens[*i].text(text))
                .collect::<Vec<_>>()
                .join(".");
            let receiver = token.text(text);
            let method_token = tokens[*names.last().unwrap_or(&at)];
            let method = method_token.text(text);
            if is_new {
                if names.len() == 1
                    && matches!(
                        name::fold(receiver).as_str(),
                        "описаниеоповещения" | "notifydescription"
                    )
                {
                    for (method_arg, context_arg) in [(0, 1), (3, 4)] {
                        let Some(arg) = args.get(method_arg).filter(|r| r.len() == 1) else {
                            continue;
                        };
                        let Some(context) = args.get(context_arg).filter(|r| r.len() == 1) else {
                            continue;
                        };
                        if let Some(value) = string(text, tokens[arg.start]) {
                            let module = tokens[context.start];
                            let to = if module.kind == T::Ident
                                && matches!(
                                    name::fold(module.text(text)).as_str(),
                                    "этотобъект" | "thisobject" | "этаформа" | "thisform"
                                ) {
                                self.index
                                    .internal(&self.item.module, &value, false)
                                    .map(|(_, to)| to)
                            } else if module.kind == T::Ident
                                && self.shadow_reason(module.text(text)).is_none()
                                && !self.implicit(module.text(text))
                            {
                                self.index.named(
                                    &self.item.module.project,
                                    module.text(text),
                                    &value,
                                    false,
                                    false,
                                )
                            } else {
                                None
                            };
                            if let Some(to) = to {
                                self.add(
                                    tokens[arg.start],
                                    tokens[arg.start],
                                    EdgeKind::ByName,
                                    CallForm::NotifyDescription,
                                    to,
                                );
                                special_literals.insert(arg.start);
                            }
                        }
                    }
                }
                continue;
            }
            // Only a standalone call takes this special argument. Constructors do not.
            if self.shadow_reason(receiver).is_none() {
                for function in &self.settings.by_name.functions {
                    if name::eq(&function.function, &full) {
                        if let Some(arg) = args.get(function.argument as usize).filter(|r| r.len() == 1) {
                            if let Some(value) = string(text, tokens[arg.start]) {
                                self.by_name(tokens[arg.start], CallForm::NameArgument, &value, true);
                                special_literals.insert(arg.start);
                            }
                        }
                    }
                }
            }
            let accessor = self.shadow_reason(receiver).is_none()
                && self
                    .settings
                    .dynamic
                    .module_accessors
                    .iter()
                    .any(|a| name::eq(a, &full));
            let dynamic_kind = if accessor {
                Some(UnresolvedKind::CommonModuleAccessor)
            } else if names.len() == 1 {
                match token.kind {
                    T::Keyword(K::Eval) => Some(UnresolvedKind::Eval),
                    T::Keyword(K::Execute) => Some(UnresolvedKind::Execute),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(kind) = dynamic_kind {
                if self.unresolved_sites.insert(token.start) {
                    self.output.unresolved.push(UnresolvedCall {
                        kind,
                        module: self.item.module.key.clone(),
                        method: self.from_method.clone(),
                        file: self.item.module.path.clone(),
                        line: token.position(self.positions).map_or(1, |p| p.0),
                        accessor: accessor.then_some(full.clone()),
                        literal_module: if accessor {
                            args.first()
                                .filter(|r| r.len() == 1)
                                .and_then(|r| string(text, tokens[r.start]))
                        } else {
                            None
                        },
                    });
                }
                if accessor {
                    if let Some(variable) = assigned_accessor(&tokens, at, close, &self.item.lexed) {
                        self.dynamic.insert(name::fold(variable.text(text)));
                    }
                    if tokens.get(close + 1).is_some_and(|t| t.kind == T::Punct(P::Dot))
                        && tokens.get(close + 2).is_some_and(|t| name_token(t))
                        && tokens
                            .get(close + 3)
                            .is_some_and(|t| t.kind == T::Punct(P::LParen))
                    {
                        self.reject(&full, tokens[close + 2], RejectReason::DynamicAccessor);
                    }
                }
                continue;
            }
            if names.len() == 1 {
                if token.kind == T::Ident {
                    let binding = self.index.internal(&self.item.module, method, true);
                    if !matches!(&binding, Some((_, Target::Internal { module, .. })) if module == &self.item.module.key)
                        && self.shadow_reason(method).is_none()
                    {
                        let (line, col) = token.position(self.positions).unwrap_or((1, 0));
                        self.output.unqualified_calls.push(UnboundCall {
                            from_module: self.item.module.key.clone(),
                            from_method: self.from_method.clone(),
                            receiver: String::new(),
                            method: method.into(),
                            file: self.item.module.path.clone(),
                            line,
                            col,
                            missing_method: true,
                        });
                    }
                    if let Some((form, to)) = binding {
                        self.add(token, method_token, EdgeKind::Call, form, to);
                    }
                }
                continue;
            }
            let folded = name::fold(receiver);
            let repository_common = self.index.common.contains_key(&folded);
            let reason = self.shadow_reason(receiver);
            if let Some(reason) = reason {
                if names.len() == 2 && (repository_common || reason == RejectReason::DynamicAccessor)
                    || names.len() == 3 && tables::collection(receiver).is_some()
                {
                    self.reject(receiver, method_token, reason);
                }
                continue;
            }
            if names.len() == 2 && matches!(folded.as_str(), "этотобъект" | "thisobject") {
                if let Some((form, to)) = self.index.internal(&self.item.module, method, false) {
                    self.add(token, method_token, EdgeKind::Call, form, to);
                }
                continue;
            }
            if self.implicit(receiver) {
                continue;
            }
            let (target_module, found, form, platform) = if names.len() == 2 {
                let found = self
                    .index
                    .find_method(&self.item.module.project, receiver, false, method, false);
                (
                    found.map_or_else(|| receiver.to_owned(), |i| self.index.modules[i].name.clone()),
                    found,
                    CallForm::CommonModule,
                    tables::platform(receiver),
                )
            } else if names.len() == 3 {
                if let Some(kind) = tables::collection(receiver) {
                    let owner = format!("{kind}.{}", tokens[names[1]].text(text));
                    (
                        format!("{}.{}", receiver, tokens[names[1]].text(text)),
                        self.index
                            .find_method(&self.item.module.project, &owner, true, method, false),
                        CallForm::Manager,
                        tables::manager_method(kind, method),
                    )
                } else {
                    continue;
                }
            } else {
                continue;
            };
            if let Some(to) = found.and_then(|i| self.index.target(i, method, false)) {
                self.add(token, method_token, EdgeKind::Call, form, to);
                continue;
            }
            if platform {
                continue;
            }
            let missing_method = found.is_some_and(|i| self.index.modules[i].belonging == Belonging::Own);
            let (line, col) = token.position(self.positions).unwrap_or((1, 0));
            self.output.unbound_calls.push(UnboundCall {
                from_module: self.item.module.key.clone(),
                from_method: self.from_method.clone(),
                receiver: target_module.clone(),
                method: method.into(),
                file: self.item.module.path.clone(),
                line,
                col,
                missing_method,
            });
            let trusted = matches!(
                self.item.module.kind,
                ModuleKind::CommonModule | ModuleKind::ManagerModule | ModuleKind::CommandModule
            ) || (self.item.module.belonging == Belonging::Own
                && matches!(
                    self.item.module.kind,
                    ModuleKind::FormModule | ModuleKind::ObjectModule | ModuleKind::RecordSetModule
                ))
                || self
                    .settings
                    .external
                    .modules
                    .iter()
                    .any(|m| Mask::new(m).matches(receiver));
            if !missing_method && (found.is_some() || form == CallForm::Manager || trusted) {
                self.add(
                    token,
                    method_token,
                    EdgeKind::Call,
                    form,
                    Target::External {
                        module: target_module,
                        method: method.into(),
                    },
                );
            } else if !missing_method {
                // Keep the active method token until other files confirm the name.
                self.pending.insert(edge(
                    &self.item.module,
                    self.from_method.clone(),
                    self.positions,
                    token,
                    method_token,
                    EdgeKind::Call,
                    form,
                    Target::External {
                        module: target_module,
                        method: method.into(),
                    },
                ));
            }
        }
        for (at, token) in tokens.iter().enumerate() {
            if let Some(value) = string(text, token) {
                let literal_site = if let Some((module, _)) = qualified_name(&value) {
                    self.index
                        .find(&self.item.module.project, module, false)
                        .is_some()
                } else {
                    self.index.internal(&self.item.module, &value, false).is_some()
                };
                if literal_site {
                    let (line, col) = token.position(self.positions).unwrap_or((1, 0));
                    self.output.literal_sites.push(LiteralSite {
                        file: self.item.module.path.clone(),
                        line,
                        col,
                        end_col: self.positions.position(token.end).map_or(col, |p| p.1),
                        text: value.clone(),
                    });
                }
                if self.settings.by_name.any_literal && !special_literals.contains(&at) {
                    self.by_name(token, CallForm::NameLiteral, &value, false);
                }
            }
        }
    }
}

fn collect_data_objects(
    item: &Parsed,
    ranges: &[Range<usize>],
    module_body: bool,
    locals: &BTreeSet<String>,
    objects: &mut BTreeMap<String, String>,
) {
    if ranges.is_empty() {
        return;
    }
    // Four preceding tokens suffice to check a standalone K.X chain. Keep each branch's tail so a shared suffix
    // can extend every chain.
    let mut state = crate::branches::BranchState::new(vec![[None; 4]]);
    let record =
        |history: &[Option<usize>; 4], next: Option<&Token>, objects: &mut BTreeMap<String, String>| {
            let [before, Some(receiver), Some(dot), Some(object)] = *history else {
                return;
            };
            let tokens = &item.lexed.tokens;
            let receiver = &tokens[receiver];
            if receiver.kind != T::Ident
                || tokens[dot].kind != T::Punct(P::Dot)
                || !name_token(&tokens[object])
                || next.is_some_and(|t| t.kind == T::Punct(P::LParen))
                || before.is_some_and(|i| matches!(tokens[i].kind, T::Punct(P::Dot) | T::Keyword(K::New)))
            {
                return;
            }
            let receiver = receiver.text(&item.text);
            let Some(kind) = tables::data_collection(receiver) else {
                return;
            };
            if locals.contains(&name::fold(receiver))
                || item
                    .module
                    .module_vars
                    .iter()
                    .any(|v| name::eq(&v.name, receiver))
                || item.implicit_names.iter().any(|v| name::eq(v, receiver))
            {
                return;
            }
            let owner: String = format!("{kind}.{}", tokens[object].text(&item.text))
                .nfc()
                .collect();
            objects
                .entry(name::fold(&owner))
                .and_modify(|value| {
                    if owner < *value {
                        *value = owner.clone();
                    }
                })
                .or_insert(owner);
        };
    // Initialization ranges start at a statement and omit the leading #If. Include directives outside the ranges
    // but skip method code.
    let traversal = if module_body {
        std::iter::once(0..item.lexed.tokens.len()).collect()
    } else {
        ranges.to_vec()
    };
    for at in traversal.iter().flat_map(|range| range.clone()) {
        let token = &item.lexed.tokens[at];
        if module_body
            && !matches!(token.kind, T::Preprocessor(_))
            && !ranges.iter().any(|range| range.contains(&at))
        {
            continue;
        }
        if item.lexed.is_deleted(token) || matches!(token.kind, T::Comment | T::Annotation) {
            continue;
        }
        if let T::Preprocessor(directive) = token.kind {
            state.directive(directive, |target, source| {
                target.extend(source);
                target.sort();
                target.dedup();
            });
            continue;
        }
        for history in &mut state.current {
            record(history, Some(token), objects);
            history.rotate_left(1);
            history[3] = Some(at);
        }
        // After four shared tokens, all branch tails match.
        if state.current.len() > 1 {
            state.current.sort();
            state.current.dedup();
        }
    }
    for history in &state.current {
        record(history, None, objects);
    }
}

fn scan(
    item: &Parsed,
    index: &Index<'_>,
    settings: &Settings,
) -> (OwnExtraction, BTreeSet<Edge>, Vec<String>) {
    let positions = LineIndex::new(&item.text);
    let mut output = empty();
    let mut pending = BTreeSet::new();
    let mut unresolved_sites = BTreeSet::new();
    let mut data_objects: BTreeMap<String, String> = BTreeMap::new();
    for (ranges, method, params) in item
        .syntax
        .methods
        .iter()
        .map(|m| (vec![m.body.clone()], Some(m.name.clone()), m.params.as_slice()))
        .chain(std::iter::once((item.syntax.body_ranges.clone(), None, &[][..])))
    {
        let tokens: Vec<_> = ranges
            .iter()
            .flat_map(|r| item.lexed.tokens[r.clone()].iter())
            .filter(|t| {
                !item.lexed.is_deleted(t)
                    && !matches!(t.kind, T::Comment | T::Preprocessor(_) | T::Annotation)
            })
            .collect();
        let locals = local_names(&item.text, &tokens, params, &item.module);
        collect_data_objects(item, &ranges, method.is_none(), &locals, &mut data_objects);
        Scope {
            item,
            index,
            settings,
            positions: &positions,
            tokens,
            from_method: method,
            locals,
            dynamic: BTreeSet::new(),
            output: &mut output,
            pending: &mut pending,
            unresolved_sites: &mut unresolved_sites,
        }
        .run();
    }
    let tokens: Vec<_> = item
        .lexed
        .tokens
        .iter()
        .filter(|t| !matches!(t.kind, T::Comment | T::Preprocessor(_)))
        .collect();
    for (at, token) in tokens.iter().enumerate() {
        if !item.lexed.is_deleted(token)
            || token.kind != T::Ident
            || at > 0 && matches!(tokens[at - 1].kind, T::Punct(P::Dot) | T::Keyword(K::New))
        {
            continue;
        }
        let mut names = vec![at];
        let mut cursor = at + 1;
        while tokens.get(cursor).is_some_and(|t| t.kind == T::Punct(P::Dot))
            && tokens.get(cursor + 1).is_some_and(|t| name_token(t))
        {
            names.push(cursor + 1);
            cursor += 2;
        }
        if !tokens.get(cursor).is_some_and(|t| t.kind == T::Punct(P::LParen)) {
            continue;
        }
        let receiver = token.text(&item.text);
        let method = tokens[*names.last().unwrap_or(&at)];
        let recognized = match names.len() {
            1 => index.internal(&item.module, receiver, true).is_some(),
            2 => {
                index.common.contains_key(&name::fold(receiver))
                    || matches!(name::fold(receiver).as_str(), "этотобъект" | "thisobject")
                        && index
                            .internal(&item.module, method.text(&item.text), false)
                            .is_some()
            }
            3 => tables::collection(receiver).is_some(),
            _ => false,
        };
        if recognized {
            let (method_line, method_col) = method.position(&positions).unwrap_or((1, 0));
            output.rejected.push(RejectedCandidate {
                file: item.module.path.clone(),
                method_line,
                method_col,
                receiver: receiver.into(),
                method: method.text(&item.text).into(),
                reason: RejectReason::DeletedBlock,
            });
        }
    }
    let mut data_objects: Vec<_> = data_objects.into_values().collect();
    data_objects.sort();
    (output, pending, data_objects)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_text_decodes_doubled_quotes_and_excludes_multiline_strings() {
        for (source, expected) in [
            ("\"Сервис.Метод\"", Some("Сервис.Метод")),
            ("\"Сервис.Ме\"\"тод\"", Some("Сервис.Ме\"тод")),
            ("\"\"", Some("")),
            ("\"Сервис.\n|Метод\"", None),
            ("\"Сервис.\r|Метод\"", None),
            ("Сервис", None),
        ] {
            let lexed = lex(source);
            assert_eq!(lexed.errors, vec![]);
            assert_eq!(string(source, &lexed.tokens[0]).as_deref(), expected);
        }
    }
}
