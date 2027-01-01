//! CLI commands and options.
use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "bsl-architect",
    version,
    about = "Architecture analyzer for 1C:Enterprise (BSL) code"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Analyze the entire project.
    Analyze(Common),
    /// Compare the base with the working tree.
    Diff(DiffArgs),
    /// Show callers and callees for a module.
    Query(QueryArgs),
    /// Create or update a GitLab MR comment.
    MrComment(CommentArgs),
    /// Print the JSON report schema.
    Schema,
}

#[derive(Args, Debug)]
pub struct Common {
    #[arg(long, default_value = ".", help = "Repository root")]
    pub repo: PathBuf,
    #[arg(long, help = "Configuration file")]
    pub config: Option<PathBuf>,
    #[arg(long, help = "Report directory (analyze/diff: bsl-architect-out)")]
    pub out: Option<PathBuf>,
    #[arg(long, value_enum, default_value = "warn", help = "Check mode")]
    pub mode: Mode,
    #[arg(long, help = "Path to the BSL Language Server JAR")]
    pub bsl_ls_jar: Option<PathBuf>,
    #[arg(long, default_value = "java", help = "Java executable")]
    pub java: PathBuf,
    #[arg(long, help = "Cache directory")]
    pub cache_dir: Option<PathBuf>,
    #[arg(long, help = "Link to artifacts")]
    pub artifacts_url: Option<String>,
    #[arg(long, help = "Pretty-print JSON")]
    pub pretty_json: bool,
    #[arg(
        long,
        default_value_t = 60_000,
        help = "Maximum MR comment length in characters"
    )]
    pub comment_max_chars: usize,
    #[arg(long, help = "EDT project pattern")]
    pub project: Vec<String>,
    #[arg(long, help = "Keep the temporary directory")]
    pub keep_temp: bool,
    #[arg(long, help = "Disable caching")]
    pub no_cache: bool,
    #[arg(long, help = "Disable Git history metrics")]
    pub no_history: bool,
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..), help = "Number of concurrent LSP runs (BSL_ARCHITECT_LSP_JOBS, default 2)")]
    pub lsp_jobs: Option<u32>,
}

impl Common {
    /// The explicit option overrides the environment variable. One process runs jobs sequentially.
    pub fn effective_lsp_jobs(&self) -> anyhow::Result<u32> {
        if let Some(jobs) = self.lsp_jobs {
            return Ok(jobs);
        }
        match std::env::var("BSL_ARCHITECT_LSP_JOBS") {
            Ok(value) => value
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| anyhow::anyhow!("BSL_ARCHITECT_LSP_JOBS must be a positive integer")),
            Err(std::env::VarError::NotPresent) => Ok(2),
            Err(error) => Err(anyhow::anyhow!("Could not read BSL_ARCHITECT_LSP_JOBS: {error}")),
        }
    }
}

#[derive(Args, Debug)]
pub struct DiffArgs {
    #[command(flatten)]
    pub common: Common,
    #[arg(long, conflicts_with = "base_dir", help = "Base Git revision")]
    pub base: Option<String>,
    #[arg(long, help = "Base directory")]
    pub base_dir: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct QueryArgs {
    #[command(flatten)]
    pub common: Common,
    #[arg(required = true, help = "Module and method patterns")]
    pub masks: Vec<String>,
    #[arg(long, default_value_t = 1, help = "Traversal depth")]
    pub depth: u32,
    #[arg(long, value_enum, default_value = "both", help = "Traversal direction")]
    pub direction: QueryDirection,
    #[arg(long, value_enum, default_value = "text", help = "Output format")]
    pub format: Format,
}

#[derive(Args, Debug)]
pub struct CommentArgs {
    #[arg(long, help = "File containing the prepared comment")]
    pub file: PathBuf,
    #[arg(long, help = "GitLab API URL")]
    pub api_url: String,
    #[arg(long, help = "GitLab project ID or path")]
    pub project: String,
    #[arg(long, help = "MR number")]
    pub mr: u64,
    #[arg(long, help = "Name of the environment variable containing the token")]
    pub token_env: String,
    #[arg(long, value_enum, default_value = "private", help = "Token type")]
    pub token_kind: Token,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Mode {
    Warn,
    Block,
}
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum QueryDirection {
    Callers,
    Callees,
    Both,
}
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Format {
    Text,
    Json,
}
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Token {
    Private,
    Job,
}

impl From<Mode> for bsla_core::RunMode {
    fn from(value: Mode) -> Self {
        match value {
            Mode::Warn => Self::Warn,
            Mode::Block => Self::Block,
        }
    }
}
impl From<QueryDirection> for bsla_core::Direction {
    fn from(value: QueryDirection) -> Self {
        match value {
            QueryDirection::Callers => Self::Callers,
            QueryDirection::Callees => Self::Callees,
            QueryDirection::Both => Self::Both,
        }
    }
}

/// Use consistent help and option labels across commands.
pub fn localized_command() -> clap::Command {
    use clap::CommandFactory;
    fn localize(command: clap::Command) -> clap::Command {
        command
            .disable_help_flag(true)
            .disable_help_subcommand(true)
            .disable_version_flag(true)
            .help_template("{about-with-newline}\nUsage: {usage}\n\n{all-args}")
            .subcommand_help_heading("Commands")
            .mut_args(|arg| arg.help_heading("Options"))
            .next_help_heading("Options")
            .arg(
                clap::Arg::new("help")
                    .short('h')
                    .long("help")
                    .help("Show help")
                    .action(clap::ArgAction::Help),
            )
            .mut_subcommands(localize)
    }
    localize(Cli::command()).arg(
        clap::Arg::new("version")
            .short('V')
            .long("version")
            .help("Show version")
            .action(clap::ArgAction::Version),
    )
}

/// Describe the error without clap's built-in formatting.
pub fn argument_error(error: &clap::Error) -> String {
    use clap::error::{ContextKind, ErrorKind};
    let reason = match error.kind() {
        ErrorKind::InvalidValue => "Invalid argument value",
        ErrorKind::UnknownArgument => "Unknown argument",
        ErrorKind::InvalidSubcommand => "Unknown command",
        ErrorKind::MissingRequiredArgument => "Missing required arguments",
        ErrorKind::MissingSubcommand => "Missing command",
        ErrorKind::ArgumentConflict => "Conflicting arguments",
        ErrorKind::ValueValidation => "Argument validation failed",
        _ => "Command-line argument error",
    };
    let details = [
        ContextKind::InvalidArg,
        ContextKind::InvalidSubcommand,
        ContextKind::InvalidValue,
        ContextKind::ValidValue,
    ]
    .iter()
    .filter_map(|key| error.get(*key))
    .map(ToString::to_string)
    .collect::<Vec<_>>()
    .join("; ");
    format!("{reason}: {details}. See --help")
}

/// Render clap's help text with the original option names.
pub fn help_text(error: &clap::Error) -> String {
    error.to_string()
}
