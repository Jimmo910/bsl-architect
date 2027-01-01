//! Results from the built-in parser and BSL Language Server.
#[path = "sources_unqualified.rs"]
mod unqualified;

use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
/// Why the parser excluded a qualified call as a module reference.
/// The merge uses this to explain LSP-only references.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum RejectReason {
    LocalName,
    ModuleVar,
    DeletedBlock,
    DynamicAccessor,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct RejectedCandidate {
    pub file: String,
    pub method_line: u32,
    pub method_col: u32, // Method name position.
    pub receiver: String,
    pub method: String,
    pub reason: RejectReason,
}

/// Built-in parser results for one revision (bsla-bsl).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct OwnExtraction {
    pub modules: Vec<Module>,
    pub edges: Vec<Edge>, // source = Own
    pub unresolved: Vec<UnresolvedCall>,
    pub unparsed: Vec<UnparsedFile>,
    pub rejected: Vec<RejectedCandidate>,
    pub unbound_calls: Vec<UnboundCall>,
    /// Unqualified calls without a local method match have an empty receiver.
    /// Required so caches lacking these calls produce a miss.
    #[serde(with = "unqualified")]
    pub unqualified_calls: Vec<UnboundCall>,
    pub literal_sites: Vec<LiteralSite>,
    pub unclassified_receivers: u32,
}

/// Reference with a free receiver that did not resolve to a repository method.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct UnboundCall {
    pub from_module: ModuleKey,
    pub from_method: Option<String>,
    pub receiver: String,
    pub method: String,
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub missing_method: bool,
}

/// Single-line literal range that may hold a reference by name.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct LiteralSite {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub end_col: u32,
    /// Unquoted contents with doubled quotes collapsed.
    pub text: String,
}

/// Method name position at a reference site returned by LSP.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Location {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub end_col: u32, // Exclusive UTF-16 end column on the starting line.
} // line 1-based, col UTF-16 0-based

/// BSL LS results for one revision (bsla-lsp). Tests and caches can
/// substitute a serialized index for the live server.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct LspIndex {
    pub server_version: String,
    pub references: BTreeMap<String, Vec<Location>>, // Key `<ModuleKey>#<declared method name>`.
    pub symbols: BTreeMap<String, Vec<String>>,      // ModuleKey to method names from documentSymbol.
}
