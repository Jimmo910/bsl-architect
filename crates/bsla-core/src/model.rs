//! Projects, modules, calls and snapshots.
use crate::name;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique module key within a snapshot, formatted as `<project>:<owner>[/<part>]`.
/// Examples include `DEMOEXT:CommonModule.Queries`,
/// `DEMOEXT:Document.Order/ManagerModule` and
/// `DEMOEXT:DataProcessor.Batch/Form.Main`.
///          "DEMOEXT:Configuration/SessionModule".
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct ModuleKey(pub String);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProjectRole {
    #[default]
    Production,
    Test,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum Belonging {
    #[default]
    Own,
    Adopted,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum ModuleKind {
    CommonModule,
    ManagerModule,
    ObjectModule,
    RecordSetModule,
    ValueManagerModule,
    FormModule,
    CommandModule,
    ApplicationModule,
    #[default]
    Unknown,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Project {
    pub name: String, // Project directory relative to the repository root.
    pub role: ProjectRole,
    pub configuration_name: String,
    pub uuid: String,
    pub is_extension: bool,
    #[serde(deserialize_with = "crate::required::value")]
    pub name_prefix: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub struct CommonModuleProps {
    pub server: bool,
    pub client_managed: bool,
    pub client_ordinary: bool,
    pub external_connection: bool,
    pub server_call: bool,
    pub global: bool,
    pub privileged: bool,
    pub return_values_reuse: String, // "DontUse" | "DuringRequest" | "DuringSession"
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct Module {
    pub key: ModuleKey,
    pub project: String,
    pub role: ProjectRole,
    pub kind: ModuleKind,
    pub owner: String, // "CommonModule.Name", "Document.Name" or "Configuration".
    #[serde(deserialize_with = "crate::required::value")]
    pub part: Option<String>, // "ManagerModule", "Form.Main", "Command.Name", etc.
    pub name: String,  // Common module name or short label such as "Document.Name/ManagerModule".
    pub path: String,  // Repository-relative .bsl path.
    #[serde(deserialize_with = "crate::required::value")]
    pub uuid: Option<String>, // Owner UUID. Forms and commands use their own UUID when available.
    pub belonging: Belonging,
    #[serde(deserialize_with = "crate::required::value")]
    pub common: Option<CommonModuleProps>,
    pub lines: u32,           // Physical lines in the file.
    pub methods: Vec<Method>, // In declaration order.
    pub module_vars: Vec<ModuleVar>,
    pub has_body: bool, // Statements outside methods in the initialization section.
    pub data_objects: Vec<String>, // Data objects whose managers this module references.
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum MethodKind {
    #[default]
    Procedure,
    Function,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct Method {
    pub name: String,
    pub kind: MethodKind,
    pub export: bool,
    pub is_async: bool,
    pub line_start: u32,
    pub line_end: u32, // One-based lines from header through EndProcedure or EndFunction.
    pub name_line: u32,
    pub name_col: u32, // Name position in the declaration. Column is zero-based in UTF-16 units as in LSP.
    /// Last physical header line, excluding the method body.
    pub header_end_line: u32,
    /// Conditional declarations map each EndIf line to a zero-based branch index.
    pub compilation_branches: BTreeMap<u32, u32>,
    pub params: Vec<String>,
    pub parameters: Vec<Param>,
    pub regions: Vec<String>,
    pub visibility: Visibility,
    pub context: MethodContext,
    pub calls_proceed: bool,
    pub complexity: u32,
    pub loops: Vec<Span>,
    pub annotations: Vec<Annotation>,  // &AtServer, &Around("Name"), etc.
    pub extension_hook: bool, // Before, After, Around or ChangeAndValidate interceptor without direct calls.
    pub body_hash: String,    // Hex SHA-256 of body tokens excluding comments and whitespace.
    pub signature_hash: String, // Hex SHA-256 of the normalized header.
    pub body_sketch: Vec<u32>, // Up to 32 smallest distinct body token trigram hashes.
    pub module_vars_used: Vec<String>, // Module variables referenced by the method.
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Annotation {
    pub name: String,
    #[serde(deserialize_with = "crate::required::value")]
    pub argument: Option<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct ModuleVar {
    pub name: String,
    pub export: bool,
    pub line: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Call,
    ByName,
    Metadata,
}

/// Recognized reference syntax.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum CallForm {
    CommonModule,      // CommonModule.Method(
    Manager,           // Documents.X.Method(
    GlobalUnqualified, // Method( in a global common module.
    Internal,          // Method( or ThisObject.Method( in the same module.
    NameArgument,      // "Module.Method" argument to a known function.
    NameProperty,      // Handler.Procedure = "Module.Method"
    NameLiteral,       // String literal matching the full name of an existing exported method.
    NotifyDescription, // New NotifyDescription("Method", Module)
    EventSubscription,
    ScheduledJob,
    OtherMetadata,
    Unrecognized, // LSP-only site without a known parser classification.
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum EdgeSource {
    Lsp,
    Own,
    Both,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// Method in a module present in the snapshot.
    Internal { module: ModuleKey, method: String },
    /// Base configuration common module or manager outside the repository,
    /// or an adopted module method absent from the extension.
    External { module: String, method: String },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Edge {
    pub kind: EdgeKind,
    pub form: CallForm,
    pub source: EdgeSource,
    #[serde(deserialize_with = "crate::required::value")]
    pub from_module: Option<ModuleKey>, // None for metadata references (.mdo).
    #[serde(deserialize_with = "crate::required::value")]
    pub from_method: Option<String>, // None for module bodies or metadata.
    #[serde(deserialize_with = "crate::required::value")]
    pub from_object: Option<String>, // Metadata uses "EventSubscription.Name" or "ScheduledJob.Name".
    pub to: Target,
    pub file: String, // Call site file (.bsl or .mdo).
    pub line: u32,
    pub col: u32, // Start of the call expression. One-based line and LSP column.
    pub method_line: u32,
    pub method_col: u32,     // Method name position used to match Call entries against LSP.
    pub method_end_col: u32, // Exclusive end of the method token or string literal.
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum UnresolvedKind {
    CommonModuleAccessor,
    Eval,
    Execute,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct UnresolvedCall {
    pub kind: UnresolvedKind,
    pub module: ModuleKey,
    #[serde(deserialize_with = "crate::required::value")]
    pub method: Option<String>,
    pub file: String,
    pub line: u32,
    #[serde(deserialize_with = "crate::required::value")]
    pub accessor: Option<String>, // Common module accessor name.
    #[serde(deserialize_with = "crate::required::value")]
    pub literal_module: Option<String>, // Module name supplied as a string literal.
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct UnparsedFile {
    pub file: String,
    #[serde(deserialize_with = "crate::required::value")]
    pub line: Option<u32>,
    pub reason: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum DiscrepancyKind {
    LspOnly,
    OwnOnly,
    SymbolLspOnly,
    SymbolOwnOnly,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Discrepancy {
    pub kind: DiscrepancyKind,
    pub file: String,
    pub line: u32,
    pub col: u32,
    #[serde(deserialize_with = "crate::required::value")]
    pub target_module: Option<String>,
    #[serde(deserialize_with = "crate::required::value")]
    pub target_method: Option<String>,
    #[serde(deserialize_with = "crate::required::value")]
    pub explained: Option<String>, // Identifier of a known discrepancy.
    pub detail: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Revision {
    #[serde(deserialize_with = "crate::required::value")]
    pub sha: Option<String>,
    pub dirty: bool,
    pub label: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct ToolInfo {
    pub analyzer_version: String,
    pub bsl_ls_version: String,
    pub java_version: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Snapshot {
    pub revision: Revision,
    pub projects: Vec<Project>,
    pub subsystems: Vec<Subsystem>,
    /// Ownership of declared objects by `<project>:<owner>` key.
    /// An own form does not change its adopted owner's status.
    pub object_belongings: std::collections::BTreeMap<String, Belonging>,
    pub modules: Vec<Module>, // Sorted by key.
    pub edges: Vec<Edge>,     // Sorted by (file, method_line, method_col, to).
    pub unresolved: Vec<UnresolvedCall>,
    pub unparsed: Vec<UnparsedFile>,
    pub discrepancies: Vec<Discrepancy>,
    pub unclassified_receivers: u32, // Calls of the form Name.Method( with an unknown receiver.
}

/// EDT project model and metadata read results.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProjectModel {
    pub projects: Vec<Project>,
    pub subsystems: Vec<Subsystem>,
    pub objects: Vec<MdObject>,
    pub metadata_refs: Vec<MetadataRef>,
    pub unparsed: Vec<UnparsedFile>,
}

impl ProjectModel {
    /// Ownership of declarations in NFC, including objects without modules.
    pub fn object_belongings(&self) -> std::collections::BTreeMap<String, Belonging> {
        self.objects
            .iter()
            .map(|object| {
                let owner = if object.kind == "Configuration" {
                    object.kind.clone()
                } else {
                    format!("{}.{}", object.kind, object.name)
                };
                (
                    name::nfc(&format!("{}:{owner}", object.project)),
                    object.belonging.clone(),
                )
            })
            .collect()
    }
}

/// EDT subsystem with direct members and a full path from the top level.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Subsystem {
    pub uuid: String,
    pub project: String,
    pub path: String,
    pub name: String,
    #[serde(deserialize_with = "crate::required::value")]
    pub parent: Option<String>,
    pub belonging: Belonging,
    pub content: Vec<String>,
    pub in_command_interface: bool,
}

/// Component or container key `<project>:<subsystem path>`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ComponentKey(pub String);

impl ComponentKey {
    /// Build a key from a project and full subsystem path.
    pub fn new(project: &str, path: &str) -> Self {
        Self(format!("{project}:{path}"))
    }
}

impl std::fmt::Display for ComponentKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Metadata object with module files.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct MdObject {
    pub project: String,
    pub kind: String,
    pub name: String,
    pub uuid: String,
    pub belonging: Belonging,
    pub common: Option<CommonModuleProps>,
    pub attributes: Vec<String>,
    pub module_files: Vec<ModuleFile>,
}

/// Module file of a metadata object.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct ModuleFile {
    /// Names available in the module without declarations.
    pub implicit_names: Vec<String>,
    pub key: ModuleKey,
    pub kind: ModuleKind,
    pub part: Option<String>,
    pub path: String,
}

/// Handler reference from a metadata file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MetadataRef {
    pub object: String,
    pub file: String,
    pub line: u32,
    pub handler: String,
}

impl ModuleKey {
    /// Build a module key from project, owner and optional part.
    pub fn new(project: &str, owner: &str, part: Option<&str>) -> Self {
        Self(match part {
            Some(part) => format!("{project}:{owner}/{part}"),
            None => format!("{project}:{owner}"),
        })
    }

    /// Return the project or an empty string if the key lacks a colon.
    pub fn project(&self) -> &str {
        self.0.split_once(':').map_or("", |(project, _)| project)
    }

    /// Module owner.
    pub fn owner(&self) -> &str {
        let owner_part = self.0.split_once(':').map_or(self.0.as_str(), |(_, tail)| tail);
        owner_part.split_once('/').map_or(owner_part, |(owner, _)| owner)
    }

    /// Optional module part.
    pub fn part(&self) -> Option<&str> {
        self.0
            .split_once(':')
            .and_then(|(_, tail)| tail.split_once('/'))
            .map(|(_, part)| part)
    }
}

impl std::fmt::Display for ModuleKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Parameter in declaration order. Distinguish absent defaults from default text.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Param {
    pub name: String,
    pub by_value: bool,
    #[serde(deserialize_with = "crate::required::value")]
    pub default: Option<String>,
}

/// One-based lines, zero-based UTF-16 columns and exclusive end.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

/// Visibility determined by the enclosing standard region.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Public,
    Internal,
    Private,
    Other,
    #[default]
    None,
}

/// Compilation directive context of the method.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum MethodContext {
    Server,
    ServerNoContext,
    Client,
    ClientAtServer,
    ClientAtServerNoContext,
    #[default]
    Unspecified,
}

impl Default for Edge {
    fn default() -> Self {
        Self {
            kind: EdgeKind::Call,
            form: CallForm::CommonModule,
            source: EdgeSource::Own,
            from_module: None,
            from_method: None,
            from_object: None,
            to: Target::External {
                module: String::new(),
                method: String::new(),
            },
            file: String::new(),
            line: 0,
            col: 0,
            method_line: 0,
            method_col: 0,
            method_end_col: 0,
        }
    }
}
