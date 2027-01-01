//! Pipeline requests, wait for readiness and verify stability.
use crate::{LspConfig, LspError, ModuleRequest, uri};
use bsla_core::{Location, LspIndex, UnparsedFile, fs, name, pos::LineIndex};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

/// Replaceable transport and clock. Return `None` on timeout and an error if the stream breaks.
pub trait Transport {
    fn send(&mut self, message: &Value) -> Result<(), LspError>;
    /// Limit process writes to the remaining operation time.
    fn send_timeout(&mut self, message: &Value, _timeout: Duration) -> Result<(), LspError> {
        self.send(message)
    }
    /// Send a window of frames in one buffer. Scripted transports may use send_timeout.
    fn send_window_timeout(&mut self, messages: &[Value], timeout: Duration) -> Result<(), LspError> {
        let start = self.elapsed();
        for message in messages {
            self.send_timeout(
                message,
                timeout.saturating_sub(self.elapsed().saturating_sub(start)),
            )?;
        }
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Value>, LspError>;
    fn elapsed(&self) -> Duration;
    /// Wait for process exit. Scripted transports have no process to stop.
    fn finish(&mut self, _timeout: Duration) -> Result<(), LspError> {
        Ok(())
    }
}

/// Keep timing measurements out of the serialized index.
#[derive(Clone, Debug, Default)]
pub struct CollectStats {
    pub initialized_after: Duration,
    pub ready_after: Duration,
    pub passes: Vec<Duration>,
    /// Sites dropped in the last complete pass.
    pub outside_root: u64,
    /// Per-file errors. Valid sites remain in the index.
    pub unparsed: Vec<UnparsedFile>,
}

struct Session<'a, T> {
    transport: &'a mut T,
    id: u64,
    root: String,
    ready: bool,
    progress_seen: bool,
    active: BTreeSet<String>,
    last_activity: Duration,
    deadline: Duration,
}
impl<'a, T: Transport> Session<'a, T> {
    fn new(transport: &'a mut T, root: &Path) -> Self {
        let last_activity = transport.elapsed();
        Self {
            transport,
            id: 0,
            root: uri::spelling(root),
            ready: false,
            progress_seen: false,
            active: BTreeSet::new(),
            last_activity,
            deadline: Duration::MAX,
        }
    }
    fn notify(&mut self, method: &str, params: Value) -> Result<(), LspError> {
        self.send(&json!({"jsonrpc":"2.0", "method":method, "params":params}))
    }
    fn send(&mut self, message: &Value) -> Result<(), LspError> {
        let remaining = self.deadline.saturating_sub(self.transport.elapsed());
        self.transport.send_timeout(message, remaining)
    }
    fn dispatch(&mut self, message: &Value) -> Result<(), LspError> {
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .ok_or_else(|| LspError::Protocol("Unexpected response without a request".into()))?;
        let params = &message["params"];
        if let Some(id) = message.get("id") {
            let result = match method {
                "window/workDoneProgress/create"
                | "client/registerCapability"
                | "client/unregisterCapability" => Value::Null,
                "workspace/configuration" => {
                    let items = params["items"].as_array().ok_or_else(|| {
                        LspError::Protocol("Missing items in workspace/configuration".into())
                    })?;
                    Value::Array(vec![Value::Null; items.len()])
                }
                "workspace/workspaceFolders" => {
                    json!([{"uri":uri::path_to_uri(Path::new(&self.root))?, "name":"revision"}])
                }
                _ => {
                    return self.send(&json!({"jsonrpc":"2.0", "id":id, "error":{"code":-32601, "message":"Unsupported client method"}}));
                }
            };
            self.send(&json!({"jsonrpc":"2.0", "id":id, "result":result}))?;
        }
        if method == "$/progress" {
            let token = params
                .get("token")
                .ok_or_else(|| LspError::Protocol("Missing progress token".into()))?
                .to_string();
            match params["value"]["kind"].as_str() {
                Some("begin") => {
                    self.progress_seen = true;
                    self.active.insert(token);
                }
                Some("end") => {
                    self.active.remove(&token);
                }
                _ => {}
            }
        }
        if method == "window/logMessage" {
            let message = params["message"].as_str().unwrap_or("");
            if ready_log_matches(message, Path::new(&self.root)) {
                self.ready = true;
            }
        }
        Ok(())
    }
    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, LspError> {
        let mut results = self.requests(method, &[params], timeout)?;
        results
            .pop()
            .ok_or_else(|| LspError::Protocol("No response to request".into()))
    }
    fn requests(
        &mut self,
        method: &str,
        params: &[Value],
        timeout: Duration,
    ) -> Result<Vec<Value>, LspError> {
        let deadline = deadline(self.transport.elapsed(), timeout)?;
        self.deadline = deadline;
        let mut pending = BTreeMap::new();
        let mut messages = Vec::with_capacity(params.len());
        for (position, params) in params.iter().enumerate() {
            self.id += 1;
            pending.insert(self.id, position);
            messages.push(json!({"jsonrpc":"2.0", "id":self.id, "method":method, "params":params}));
        }
        self.transport
            .send_window_timeout(&messages, deadline.saturating_sub(self.transport.elapsed()))?;
        let mut results = vec![Value::Null; params.len()];
        while !pending.is_empty() {
            let remaining = deadline.saturating_sub(self.transport.elapsed());
            if remaining.is_zero() {
                return Err(LspError::RequestTimeout(method.into()));
            }
            let message = self
                .transport
                .receive(remaining)?
                .ok_or_else(|| LspError::RequestTimeout(method.into()))?;
            self.last_activity = self.transport.elapsed();
            if message.get("method").is_some() {
                self.dispatch(&message)?;
                continue;
            }
            let position = message
                .get("id")
                .and_then(Value::as_u64)
                .and_then(|id| pending.remove(&id))
                .ok_or_else(|| LspError::Protocol("Response ID does not match request ID".into()))?;
            if let Some(error) = message.get("error") {
                return Err(LspError::Rpc {
                    code: error["code"].as_i64().unwrap_or(-32603),
                    message: error["message"].as_str().unwrap_or("Unknown server error").into(),
                });
            }
            results[position] = message
                .get("result")
                .cloned()
                .ok_or_else(|| LspError::Protocol("Missing result in response".into()))?;
        }
        Ok(results)
    }
    fn wait_ready(&mut self, deadline: Duration, progress_fallback: bool) -> Result<(), LspError> {
        self.deadline = deadline;
        let quiet = Duration::from_secs(1);
        loop {
            if self.ready {
                return Ok(());
            }
            let now = self.transport.elapsed();
            if progress_fallback
                && self.progress_seen
                && self.active.is_empty()
                && now.saturating_sub(self.last_activity) >= quiet
            {
                return Ok(());
            }
            let remaining = deadline.saturating_sub(now);
            if remaining.is_zero() {
                return Err(LspError::ReadinessTimeout);
            }
            let wait = if progress_fallback && self.progress_seen && self.active.is_empty() {
                remaining.min(quiet.saturating_sub(now.saturating_sub(self.last_activity)))
            } else {
                remaining
            };
            if let Some(message) = self.transport.receive(wait)? {
                self.last_activity = self.transport.elapsed();
                self.dispatch(&message)?;
            }
        }
    }
}

pub(crate) fn ready_log_matches(message: &str, root: &Path) -> bool {
    message
        .split_once("Workspace ")
        .and_then(|(_, tail)| tail.split_once(" is ready"))
        .is_some_and(|(path, _)| uri::normalized(Path::new(path)) == uri::normalized(root))
}

fn deadline(now: Duration, timeout: Duration) -> Result<Duration, LspError> {
    now.checked_add(timeout)
        .filter(|_| std::time::Instant::now().checked_add(timeout).is_some())
        .ok_or_else(|| LspError::Protocol("Configured timeout is too large".into()))
}

/// Collect from a process or scripted transport. Validate coordinates and file contents relative to
/// `revision_root`.
pub fn collect_with_transport<T: Transport>(
    transport: &mut T,
    cfg: &LspConfig,
    revision_root: &Path,
    modules: &[ModuleRequest],
    server_version: &str,
) -> Result<(LspIndex, CollectStats), LspError> {
    collect_workspace_with_transport(
        transport,
        cfg,
        revision_root,
        revision_root,
        modules,
        server_version,
    )
}

/// Collect in a workspace inside the revision and return paths relative to the revision root.
pub fn collect_workspace_with_transport<T: Transport>(
    transport: &mut T,
    cfg: &LspConfig,
    revision_root: &Path,
    workspace_root: &Path,
    modules: &[ModuleRequest],
    server_version: &str,
) -> Result<(LspIndex, CollectStats), LspError> {
    if cfg.pipeline == 0 {
        return Err(LspError::Protocol("lsp.pipeline must be positive".into()));
    }
    let (root, workspace) = crate::workspace_roots(revision_root, workspace_root)?;
    let root_uri = uri::path_to_uri(&workspace)?;
    let mut requested = Vec::new();
    for module in modules {
        let path = Path::new(&module.rel_path);
        if path.is_absolute()
            || path.components().any(|part| {
                matches!(
                    part,
                    std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )
            })
            || module.rel_path.contains('\\')
        {
            return Err(LspError::Protocol(
                "Module path must be relative and cannot contain '..'".into(),
            ));
        }
        let document_uri = uri::path_to_uri(&root.join(path))?;
        if uri::relative(&workspace, &document_uri)?.is_some() {
            requested.push(module);
        }
    }
    let mut session = Session::new(transport, &workspace);
    let deadline = deadline(session.transport.elapsed(), cfg.startup_timeout)?;
    self::deadline(session.transport.elapsed(), cfg.request_timeout)?;
    let initialize = session.request("initialize", json!({
        "processId":std::process::id(), "rootUri":root_uri,
        "workspaceFolders":[{"uri":root_uri, "name":"revision"}],
        "capabilities":{"window":{"workDoneProgress":true}, "textDocument":{"documentSymbol":{"hierarchicalDocumentSymbolSupport":true}}}
    }), cfg.startup_timeout).map_err(|error| match error { LspError::RequestTimeout(_) => LspError::ReadinessTimeout, other => other })?;
    if initialize["capabilities"]["positionEncoding"]
        .as_str()
        .is_some_and(|encoding| encoding != "utf-16")
    {
        return Err(LspError::Protocol("Server positions must use UTF-16".into()));
    }
    let mut stats = CollectStats {
        initialized_after: session.transport.elapsed(),
        ..CollectStats::default()
    };
    session.notify("initialized", json!({}))?;
    session.wait_ready(deadline, server_version.trim() == "1.0.7")?;
    stats.ready_after = session.transport.elapsed();
    let mut previous = None;
    let mut texts = BTreeMap::new();
    for _ in 0..cfg.max_passes {
        let start = session.transport.elapsed();
        let mut index = LspIndex {
            server_version: server_version.into(),
            symbols: BTreeMap::new(),
            references: BTreeMap::new(),
        };
        stats.outside_root = 0;
        let mut unparsed = BTreeMap::new();
        let mut references = Vec::new();
        for window in requested.chunks(cfg.pipeline as usize) {
            let params = window
                .iter()
                .map(|module| {
                    Ok(json!({"textDocument":{"uri":uri::path_to_uri(&root.join(&module.rel_path))?}}))
                })
                .collect::<Result<Vec<Value>, LspError>>()?;
            let responses = session.requests("textDocument/documentSymbol", &params, cfg.request_timeout)?;
            for (module, result) in window.iter().zip(responses) {
                let document_uri = uri::path_to_uri(&root.join(&module.rel_path))?;
                let mut symbols = Vec::new();
                parse_symbols(&result, &mut symbols)?;
                symbols.sort_by(|left, right| (left.1, left.2, &left.0).cmp(&(right.1, right.2, &right.0)));
                symbols.dedup();
                let mut names = BTreeMap::new();
                let mut unique_names = Vec::new();
                for (name, line, col) in symbols {
                    // Query every declaration and take the name spelling from the first.
                    let name = names.entry(name::fold(&name)).or_insert_with(|| {
                        unique_names.push(name.clone());
                        name
                    });
                    references.push((format!("{}#{name}", module.key.0), json!({"textDocument":{"uri":document_uri}, "position":{"line":line,"character":col}, "context":{"includeDeclaration":false}})));
                }
                index.symbols.insert(module.key.0.clone(), unique_names);
            }
        }
        for window in references.chunks(cfg.pipeline as usize) {
            let params: Vec<_> = window.iter().map(|(_, params)| params.clone()).collect();
            let responses = session.requests("textDocument/references", &params, cfg.request_timeout)?;
            for ((key, _), result) in window.iter().zip(responses) {
                let mut locations = Vec::new();
                for location in array_or_null(&result)? {
                    let source_uri = location["uri"]
                        .as_str()
                        .ok_or_else(|| LspError::Protocol("Missing reference URI".into()))?;
                    if let Some(file) = uri::relative(&root, source_uri)? {
                        let (line, col) = position(&location["range"]["start"])?;
                        let end = position(&location["range"]["end"])?;
                        let actual_path = uri::uri_to_path(source_uri)?;
                        let source = texts.entry(actual_path.clone()).or_insert_with(|| {
                            fs::read_text(&actual_path)
                                .map(SourcePositions::new)
                                .map_err(|error| {
                                    // Keep absolute paths from filesystem errors out of snapshot data.
                                    if error.to_string().starts_with("Invalid UTF-8") {
                                        "Invalid UTF-8 in source file".to_string()
                                    } else {
                                        format!("Could not read source file: {}", error.root_cause())
                                    }
                                })
                        });
                        let source = match source {
                            Ok(source) => source,
                            Err(reason) => {
                                unparsed.insert(
                                    file.clone(),
                                    UnparsedFile {
                                        file,
                                        line: None,
                                        reason: reason.clone(),
                                    },
                                );
                                continue;
                            }
                        };
                        let (line, col, end_col) = source.translate_range((line, col), end)?;
                        locations.push(Location {
                            file,
                            line,
                            col,
                            end_col,
                        });
                    } else {
                        stats.outside_root += 1;
                    }
                }
                index.references.entry(key.clone()).or_default().extend(locations);
            }
        }
        for locations in index.references.values_mut() {
            locations.sort();
            locations.dedup();
        }
        stats
            .passes
            .push(session.transport.elapsed().saturating_sub(start));
        stats.unparsed = unparsed.into_values().collect();
        if previous.as_ref() == Some(&index) {
            return Ok((index, stats));
        }
        previous = Some(index);
    }
    Err(LspError::Unstable(cfg.max_passes))
}

fn array_or_null(value: &Value) -> Result<&[Value], LspError> {
    if value.is_null() {
        Ok(&[])
    } else {
        value
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| LspError::Protocol("Expected an array or null".into()))
    }
}
fn position(value: &Value) -> Result<(u32, u32), LspError> {
    let component = |key: &str| {
        value[key]
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .ok_or_else(|| LspError::Protocol(format!("Invalid position {key}")))
    };
    Ok((component("line")?, component("character")?))
}
fn parse_symbols(value: &Value, output: &mut Vec<(String, u32, u32)>) -> Result<(), LspError> {
    for symbol in array_or_null(value)? {
        let kind = symbol["kind"]
            .as_u64()
            .filter(|kind| (1..=26).contains(kind))
            .ok_or_else(|| LspError::Protocol("Invalid symbol kind".into()))?;
        let name = symbol["name"]
            .as_str()
            .ok_or_else(|| LspError::Protocol("Missing symbol name".into()))?;
        let (line, col) = position(&symbol["selectionRange"]["start"])?;
        position(&symbol["selectionRange"]["end"])?;
        position(&symbol["range"]["start"])?;
        position(&symbol["range"]["end"])?;
        // BSL LS classifies BSL event handler methods as Event symbols.
        if matches!(kind, 6 | 12 | 24) {
            output.push((name.into(), line, col));
        }
        if let Some(children) = symbol.get("children") {
            parse_symbols(children, output)?;
        }
    }
    Ok(())
}

/// Both supported JARs count lone CR as a line break and columns in Unicode characters despite advertising UTF-16
/// position encoding.
struct SourcePositions {
    text: String,
    index: LineIndex,
}
impl SourcePositions {
    fn new(text: String) -> Self {
        let index = LineIndex::new(&text);
        Self { text, index }
    }
    fn translate_range(&self, start: (u32, u32), end: (u32, u32)) -> Result<(u32, u32, u32), LspError> {
        if end < start {
            return Err(LspError::Protocol("LSP range ends before it starts".into()));
        }
        let (line, col) = self.translate(start.0, start.1)?;
        let (end_line, mut end_col) = self.translate(end.0, end.1)?;
        if end_line != line {
            let offset = self
                .index
                .offset(line, 0)
                .ok_or_else(|| LspError::Protocol("Missing start line in LSP range".into()))?;
            let tail = &self.text[offset..];
            let length = tail.find(['\r', '\n']).unwrap_or(tail.len());
            end_col = tail[..length].encode_utf16().count() as u32;
        }
        Ok((line, col, end_col))
    }
    fn translate(&self, line: u32, col: u32) -> Result<(u32, u32), LspError> {
        let invalid = || LspError::Protocol(format!("Server position outside file: {line}:{col}"));
        let start = self
            .index
            .offset(line.checked_add(1).ok_or_else(invalid)?, 0)
            .ok_or_else(invalid)?;
        let tail = &self.text[start..];
        let end = tail.find(['\r', '\n']).unwrap_or(tail.len());
        for (characters, (offset, _)) in tail[..end].char_indices().enumerate() {
            if characters == col as usize {
                return self.index.position(start + offset).ok_or_else(invalid);
            }
        }
        if tail[..end].chars().count() == col as usize {
            return self.index.position(start + end).ok_or_else(invalid);
        }
        Err(invalid())
    }
}

pub(crate) fn shutdown<T: Transport>(transport: &mut T, timeout: Duration) -> Result<(), LspError> {
    let mut session = Session::new(transport, Path::new("/"));
    // LSP permits signed 32-bit integer IDs.
    session.id = i32::MAX as u64 - 1;
    let result = session.request("shutdown", Value::Null, timeout);
    let exit = session.notify("exit", Value::Null);
    result?;
    exit?;
    session
        .transport
        .finish(session.deadline.saturating_sub(session.transport.elapsed()))
}
