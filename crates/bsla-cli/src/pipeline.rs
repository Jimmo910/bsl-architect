//! Revision pipeline, metrics, reports and exit codes.
use crate::{
    args::*,
    cache::{Cache, CacheKey, CachedRevision},
    export,
    git::Repository,
    gitlab::{GitLab, TokenKind},
    lsp_workspace::{Run, workspace_path, workspace_project},
    workdir::WorkDir,
};
use anyhow::{Context, Result, ensure};
use bsla_core::{fs, mask::Mask, name, *};
use bsla_lsp::{CollectStats, LspConfig, ModuleRequest};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};

fn duration_text(label: &str, seconds: f64) -> String {
    format!("{label}: {} s", bsla_core::boundaries::decimal(seconds, 3))
}

#[derive(Default, Serialize)]
pub struct Timings(BTreeMap<String, f64>);
impl Timings {
    fn record(&mut self, label: &str, started: Instant) {
        self.duration(label, started.elapsed());
    }
    fn duration(&mut self, label: &str, elapsed: Duration) {
        let seconds = elapsed.as_secs_f64();
        eprintln!("{}", duration_text(label, seconds));
        self.0.insert(label.into(), seconds);
    }
    fn lsp(&mut self, label: &str, stats: &CollectStats) {
        self.0.insert(
            format!("{label}.initialize"),
            stats.initialized_after.as_secs_f64(),
        );
        self.0
            .insert(format!("{label}.ready"), stats.ready_after.as_secs_f64());
        for (index, duration) in stats.passes.iter().enumerate() {
            self.0
                .insert(format!("{label}.pass{}", index + 1), duration.as_secs_f64());
        }
    }

    fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }
}

/// Both revisions share the server process limit. Release the permit even on panic.
struct LspJobs {
    limit: u32,
    available: Mutex<u32>,
    changed: Condvar,
}

impl LspJobs {
    fn new(limit: u32) -> Self {
        Self {
            limit,
            available: Mutex::new(limit),
            changed: Condvar::new(),
        }
    }

    fn acquire(&self) -> LspPermit<'_> {
        let mut available = self.available.lock().unwrap_or_else(|e| e.into_inner());
        while *available == 0 {
            available = self.changed.wait(available).unwrap_or_else(|e| e.into_inner());
        }
        *available -= 1;
        LspPermit(self)
    }
}

struct LspPermit<'a>(&'a LspJobs);
impl Drop for LspPermit<'_> {
    fn drop(&mut self) {
        *self.0.available.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.0.changed.notify_one();
    }
}

fn joined<T>(thread: std::thread::Result<T>) -> T {
    thread.unwrap_or_else(|payload| std::panic::resume_unwind(payload))
}

fn run_pair<A: Send, B: Send>(
    parallel: bool,
    first: impl FnOnce() -> A + Send,
    second: impl FnOnce() -> B + Send,
) -> (A, B) {
    if !parallel {
        return (first(), second());
    }
    std::thread::scope(|scope| {
        let first = scope.spawn(first);
        let second = scope.spawn(second);
        // Both branches must release their processes before propagating errors or panics.
        let first = first.join();
        let second = second.join();
        (joined(first), joined(second))
    })
}

/// Try the explicit base, then the CI variable, then the merge base with origin/main.
pub fn resolve_base(repo: &Repository, explicit: Option<&str>, ci: Option<&str>) -> Result<String> {
    if let Some(revision) = explicit.or(ci.filter(|value| !value.trim().is_empty())) {
        repo.resolve(revision)
    } else {
        repo.merge_base("origin/main", "HEAD")
    }
}

pub fn run(command: Command) -> Result<u8> {
    match command {
        Command::Schema => {
            println!("{}", bsla_report::schema());
            Ok(0)
        }
        Command::MrComment(args) => {
            let body = fs::read_text(args.file)?;
            let kind = match args.token_kind {
                Token::Private => TokenKind::Private,
                Token::Job => TokenKind::Job,
            };
            let action = GitLab::from_env(&args.api_url, &args.project, args.mr, &args.token_env, kind)?
                .upsert(&body)?;
            eprintln!("MR comment saved: {action:?}");
            eprintln!("Exit code: 0 - comment saved");
            Ok(0)
        }
        Command::Analyze(common) => analyze(common, None, None),
        Command::Diff(args) => analyze(args.common, Some((args.base, args.base_dir)), None),
        Command::Query(args) => analyze(
            args.common,
            None,
            Some((args.masks, args.direction.into(), args.depth, args.format)),
        ),
    }
}

type BaseArgs = (Option<String>, Option<PathBuf>);
type QueryArgs = (Vec<String>, Direction, u32, Format);

fn analyze(mut common: Common, base_args: Option<BaseArgs>, query_args: Option<QueryArgs>) -> Result<u8> {
    let memory = crate::memory::Monitor::start(common.bsl_ls_jar.as_deref());
    let base_is_directory = base_args
        .as_ref()
        .is_some_and(|(_, directory)| directory.is_some());
    ensure!(
        common.comment_max_chars >= 4000,
        "--comment-max-chars: minimum value is 4000"
    );
    let lsp_jobs = common.effective_lsp_jobs()?;
    let jobs = LspJobs::new(lsp_jobs);
    if query_args.is_none() && common.out.is_none() {
        common.out = Some(PathBuf::from("bsl-architect-out"));
    }
    let is_diff = base_args.is_some();
    let total = Instant::now();
    let mut timings = Timings::default();
    let root = std::fs::canonicalize(fs::extended(&common.repo))
        .context("Could not open the repository directory")?;
    ensure!(root.is_dir(), "Repository path is not a directory");
    let started = Instant::now();
    if let Some(config) = &common.config {
        let path = if config.is_absolute() {
            config.clone()
        } else {
            root.join(config)
        };
        ensure!(path.is_file(), "Specified configuration file not found");
    }
    let loaded = bsla_rules::load(&root, common.config.as_deref())?;
    timings.record("settings", started);
    let jar = common
        .bsl_ls_jar
        .clone()
        .or_else(|| {
            std::env::var_os("BSL_LS_JAR")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        })
        .context("BSL Language Server is required: specify --bsl-ls-jar <path> or BSL_LS_JAR")?;
    let jar = std::fs::canonicalize(fs::extended(jar)).context("BSL Language Server JAR not found")?;
    let work = WorkDir::new(common.keep_temp)?;
    let java = if common.java.components().count() > 1 {
        std::path::absolute(&common.java)?
    } else {
        common.java.clone()
    };
    let cfg = LspConfig {
        java,
        jar,
        jvm_args: loaded.settings.lsp.jvm_args.clone(),
        startup_timeout: Duration::from_secs(loaded.settings.lsp.startup_timeout_s),
        request_timeout: Duration::from_secs(loaded.settings.lsp.request_timeout_s),
        max_passes: loaded.settings.lsp.max_passes,
        pipeline: loaded.settings.lsp.pipeline,
        work_dir: work.path().join("server"),
    };
    let repository = Repository::discover(&root)
        .ok()
        .filter(|repo| std::fs::canonicalize(repo.root()).ok().as_ref() == Some(&root));
    if repository.is_none() {
        eprintln!("Git unavailable or directory outside a repository: unknown revision");
    }
    let head_sha = repository.as_ref().and_then(|repo| repo.head().ok());
    let base = if let Some((explicit, directory)) = base_args {
        if let Some(directory) = directory {
            let directory = std::fs::canonicalize(fs::extended(directory))
                .context("Could not open the base directory")?;
            ensure!(directory.is_dir(), "Base path is not a directory");
            Some((
                directory,
                Revision {
                    sha: None,
                    dirty: false,
                    label: "base-dir".into(),
                },
            ))
        } else {
            let repo = repository.as_ref().context(
                "Comparing revisions requires a Git repository. Use --base-dir to compare directories",
            )?;
            let ci = std::env::var("CI_MERGE_REQUEST_DIFF_BASE_SHA").ok();
            let sha = resolve_base(repo, explicit.as_deref(), ci.as_deref())?;
            let started = Instant::now();
            let path = work
                .path()
                .join("base")
                .join(root.file_name().context("Repository root has no name")?);
            std::fs::create_dir_all(fs::extended(&path)).context("Could not create the base directory")?;
            export::revision(repo, &sha, &path)?;
            export_settings(repo, &sha, &root, &path, common.config.as_deref())?;
            timings.record("base.export", started);
            Some((
                path,
                Revision {
                    sha: Some(sha.clone()),
                    dirty: false,
                    label: sha,
                },
            ))
        }
    } else {
        None
    };
    let started = Instant::now();
    let tool = ToolInfo {
        analyzer_version: env!("CARGO_PKG_VERSION").into(),
        bsl_ls_version: bsla_lsp::server_version(&cfg)?,
        java_version: bsla_lsp::java_version(&cfg)?,
    };
    timings.record("versions", started);
    let context = ContextData {
        common: &common,
        settings: &loaded.settings,
        cfg: &cfg,
        version: &tool.bsl_ls_version,
        repository: repository.as_ref(),
        allow_empty: is_diff,
        jobs: &jobs,
    };
    let started = Instant::now();
    let base_loaded = base
        .as_ref()
        .map(|(base_root, _)| {
            let config = revision_config(&root, base_root, common.config.as_deref());
            bsla_rules::load_base(base_root, config.as_deref(), Some(&loaded.settings.components))
        })
        .transpose()?;
    if base_loaded.is_some() {
        timings.record("base.settings", started);
    }
    let head_info = Revision {
        sha: head_sha,
        dirty: false,
        label: "HEAD".into(),
    };
    let history_base_root = base.as_ref().map(|(root, _)| root.clone());
    let head_run = || {
        let mut timings = Timings::default();
        let result = revision(&context, &root, head_info, "head", &mut timings);
        (result, timings)
    };
    let base_run = || {
        let mut timings = Timings::default();
        let result = base
            .map(|(root, info)| {
                let settings = &base_loaded
                    .as_ref()
                    .context("Base settings were not loaded")?
                    .settings;
                let cfg = lsp_settings(&cfg, settings);
                let context = ContextData {
                    settings,
                    cfg: &cfg,
                    ..context
                };
                revision(&context, &root, info, "base", &mut timings).map(|(snapshot, _)| snapshot)
            })
            .transpose();
        (result, timings)
    };
    let ((head, head_timings), (base, base_timings)) = run_pair(lsp_jobs > 1, head_run, base_run);
    timings.extend(head_timings);
    timings.extend(base_timings);
    let (head, unbound) = head?;
    let base = base?;
    let started = Instant::now();
    let history_cache = Cache::new(common.cache_dir.as_deref());
    let mut history_data = crate::history::collect(
        &root,
        base.as_ref().unwrap_or(&head),
        &loaded.settings.history,
        common.no_history,
        base_is_directory,
        (!common.no_cache).then_some(history_cache.root()),
    );
    let history_elapsed = started.elapsed();
    if is_diff {
        ensure!(
            !head.projects.is_empty()
                || base.as_ref().is_some_and(|s| !s.projects.is_empty())
                || !head.unparsed.is_empty()
                || base.as_ref().is_some_and(|s| !s.unparsed.is_empty()),
            "No EDT projects match the selection in either revision"
        );
    }
    let started = Instant::now();
    let matched = base
        .as_ref()
        .map(|base| bsla_diff::match_revisions(base, &head, &unbound));
    let hints = matched
        .as_ref()
        .map(bsla_diff::split_topic_hints)
        .unwrap_or_default();
    bsla_graph::components::validate_architecture(&head, &loaded.settings.architecture)
        .map_err(anyhow::Error::msg)?;
    let base_metrics = base
        .as_ref()
        .zip(base_loaded.as_ref())
        .map(|(base, settings)| bsla_graph::metrics(base, &settings.settings, &hints));
    let head_hints = matched
        .as_ref()
        .map(|matched| bsla_diff::split_topic_hints_head(matched, &head))
        .unwrap_or_default();
    let head_metrics = bsla_graph::metrics(&head, &loaded.settings, &head_hints);
    let diff = match (&matched, &base, &base_metrics) {
        (Some(matched), Some(base), Some(metrics)) => Some(bsla_diff::diff_with_match_public_api(
            matched,
            base,
            metrics,
            &head,
            &head_metrics,
            &unbound,
            &loaded.settings.public_api,
        )),
        _ => None,
    };
    timings.record("metrics_diff", started);
    let started = Instant::now();
    let history_changed_modules = history_data.info.as_ref().and_then(|_| {
        base.as_ref()
            .zip(history_base_root.as_ref())
            .zip(diff.as_ref())
            .map(|((base, base_root), diff)| {
                crate::history::changed_modules(&root, base_root, &head, base, diff)
            })
    });
    if let Some(info) = &mut history_data.info {
        let snapshot = base.as_ref().unwrap_or(&head);
        bsla_graph::history::enrich(
            info,
            snapshot,
            base_metrics.as_ref().unwrap_or(&head_metrics),
            history_data
                .bound
                .iter()
                .map(|c| (c.files, c.modules.clone(), c.objects.len())),
            &loaded.settings.history,
        );
    }
    timings.duration("history", history_elapsed + started.elapsed());
    let query = query_args.as_ref().map(|(masks, direction, depth, _)| {
        bsla_graph::query_with_reference(
            &head,
            masks,
            direction.clone(),
            *depth,
            &head_metrics,
            history_data.info.as_ref(),
        )
    });
    let started = Instant::now();
    let evaluation = if query_args.is_some() {
        bsla_rules::Evaluation::default()
    } else {
        bsla_rules::evaluate(&bsla_rules::RuleInput {
            history: history_data.info.as_ref(),
            history_changed_modules: history_changed_modules.as_ref(),
            head: &head,
            head_metrics: &head_metrics,
            base: base.as_ref().zip(base_metrics.as_ref()),
            diff: diff.as_ref(),
            settings: &loaded.settings,
        })
    };
    let findings = evaluation.findings;
    let run_mode = common.mode.into();
    let decision = bsla_rules::decide(&findings, run_mode);
    let summary = Summary {
        modules: head.modules.len() as u32,
        methods: head.modules.iter().map(|m| m.methods.len() as u32).sum(),
        edges: head.edges.len() as u32,
        cycles: head_metrics.cycles.len() as u32,
        unresolved: head.unresolved.len() as u32,
        unparsed: head
            .unparsed
            .iter()
            .map(|u| &u.file)
            .collect::<BTreeSet<_>>()
            .len() as u32,
        discrepancies_unexplained: head
            .discrepancies
            .iter()
            .filter(|d| d.explained.is_none())
            .count() as u32,
        findings_info: findings.iter().filter(|f| f.level == Level::Info).count() as u32,
        findings_warn: findings.iter().filter(|f| f.level == Level::Warn).count() as u32,
        findings_block: findings.iter().filter(|f| f.level == Level::Block).count() as u32,
        exit_code: decision.code,
        exit_reason: decision.reason,
    };
    let mut report = Report {
        schema_version: SCHEMA_VERSION.into(),
        history: history_data.info.clone(),
        history_note: history_data.note.clone(),
        tool,
        mode: if query.is_some() {
            ReportMode::Query
        } else if base.is_some() {
            ReportMode::Diff
        } else {
            ReportMode::Project
        },
        run_mode: common.mode.into(),
        settings: SettingsBlock {
            file: loaded.file,
            effective: loaded.settings,
            deviations: loaded.deviations,
        },
        head,
        head_metrics,
        base,
        base_metrics,
        diff,
        query,
        findings,
        checks: evaluation.checks,
        summary,
    };
    report.normalize();
    // The cache is up to date. Only matching needs the sketches, so omit them from the report.
    for snapshot in std::iter::once(&mut report.head).chain(report.base.iter_mut()) {
        for method in snapshot.modules.iter_mut().flat_map(|m| &mut m.methods) {
            method.body_sketch.clear();
        }
    }
    timings.record("evaluate", started);
    let started = Instant::now();
    if let Some(out) = &common.out {
        crate::report_output::write_architecture_json(out, &report, common.pretty_json)?;
        fs::write_text_atomic(out.join("architecture.html"), &bsla_report::render_html(&report))?;
        if report.mode != ReportMode::Query {
            fs::write_text_atomic(out.join("mr-comment.md"), &report_comment(&report, &common))?;
        }
    }
    if let Some((_, _, _, format)) = query_args {
        match format {
            Format::Json => print!("{}", report_json(&report, &common)),
            Format::Text => {
                if let Some(query) = &report.query {
                    let labels = bsla_core::label::LabelContext::new(&report.head, report.base.as_ref());
                    print!("{}", crate::query_text::render(query, &labels));
                    print!(
                        "{}",
                        crate::query_text::render_reference(query, &report.head_metrics, &labels)
                    );
                }
            }
        }
    }
    timings.record("render", started);
    timings.record("total", total);
    let memory = memory.finish();
    if let Some(out) = &common.out {
        fs::write_text_atomic(
            out.join("timings.json"),
            &serde_json::to_string_pretty(&memory.with_timings(&timings))?,
        )?;
    }
    eprintln!(
        "{}",
        crate::history::summary(history_data.info.as_ref(), history_data.note.as_deref())
    );
    eprint!("{}", bsla_report::render_reference_chains(&report));
    let summary = bsla_report::render_summary(&report);
    if report.mode == ReportMode::Query {
        for line in summary.lines().filter(|line| !line.starts_with("Findings:")) {
            eprintln!("{line}");
        }
    } else {
        eprint!("{summary}");
    }
    Ok(report.summary.exit_code as u8)
}

#[cfg(test)]
fn coverage_summary(c: &SubsystemCoverage) -> String {
    bsla_report::subsystem_coverage_summary(c)
}

fn report_json(report: &Report, common: &Common) -> String {
    if common.pretty_json {
        bsla_report::render_json_pretty(report)
    } else {
        bsla_report::render_json(report)
    }
}

fn report_comment(report: &Report, common: &Common) -> String {
    bsla_report::render_comment(
        report,
        &bsla_report::CommentOptions {
            artifacts_url: common.artifacts_url.clone(),
            max_chars: common.comment_max_chars,
        },
    )
}

struct ContextData<'a> {
    common: &'a Common,
    settings: &'a Settings,
    cfg: &'a LspConfig,
    version: &'a str,
    repository: Option<&'a Repository>,
    allow_empty: bool,
    jobs: &'a LspJobs,
}

fn revision(
    context: &ContextData<'_>,
    root: &Path,
    mut info: Revision,
    label: &str,
    timings: &mut Timings,
) -> Result<(Snapshot, Vec<UnboundCall>)> {
    let started = Instant::now();
    let (model, all_model, excluded) = selected_model(root, context.settings, &context.common.project);
    ensure!(
        context.allow_empty || !model.projects.is_empty() || !model.unparsed.is_empty(),
        "No EDT projects found or none match --project"
    );
    if label == "head" {
        info.dirty = match context.repository {
            Some(repo) => head_dirty(repo, info.sha.as_deref(), &all_model)?,
            None => true,
        };
    }
    timings.record(&format!("{label}.model"), started);
    let cache = Cache::new(context.common.cache_dir.as_deref());
    let mut graph_settings = context.settings.clone();
    graph_settings.projects.exclude.extend(excluded.iter().cloned());
    // The root project role depends on a directory name outside the SHA. The pipeline version prevents reuse of
    // incompatible entries.
    let cache_version = format!(
        "{}:cli-r5:{:?}",
        env!("CARGO_PKG_VERSION"),
        model.projects.iter().find(|p| p.name == ".").map(|p| &p.role)
    );
    let key = if context.common.no_cache {
        None
    } else {
        info.sha
            .as_deref()
            .map(|sha| CacheKey::new(sha, &cache_version, context.version, &graph_settings))
            .transpose()?
    };
    let collisions = collisions(&model, &all_model);
    crate::lsp_workspace::ensure_runs(&model, &all_model)?;
    let cached = key.as_ref().and_then(|key| cache.load(key, info.dirty));
    let pair = if let Some(pair) = cached {
        eprintln!("{label}: cache");
        pair
    } else {
        let start = Instant::now();
        let own = std::thread::scope(|scope| {
            let own = scope.spawn(|| {
                let started = Instant::now();
                let result = bsla_bsl::extract(root, &model, context.settings);
                (result, started.elapsed())
            });
            let lsp = collect_runs(context, root, &model, &excluded, &collisions, label, timings);
            let (own, elapsed) = own
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
            timings.duration(&format!("{label}.own"), elapsed);
            lsp.map(|(lsp, unparsed)| {
                let mut own = own;
                own.unparsed.extend(unparsed);
                own.normalize();
                CachedRevision { own, lsp }
            })
        })?;
        timings.record(&format!("{label}.sources"), start);
        if let Some(key) = &key {
            cache.store(key, info.dirty, &own)?;
        }
        own
    };
    let started = Instant::now();
    let (snapshot, unbound) = merge_revision(pair, model, info, &collisions);
    timings.record(&format!("{label}.merge"), started);
    Ok((snapshot, unbound))
}

fn merge_revision(
    mut pair: CachedRevision,
    model: ProjectModel,
    info: Revision,
    collisions: &BTreeSet<String>,
) -> (Snapshot, Vec<UnboundCall>) {
    // Reload the model for diagnostics even on a cache hit.
    let source_files: BTreeSet<_> = model
        .objects
        .iter()
        .flat_map(|object| &object.module_files)
        .map(|file| file.path.as_str())
        .collect();
    // Reuse BSL and LSP diagnostics from the cache. Always read metadata and unassigned file diagnostics from the
    // current model to reflect XML reader changes.
    pair.own
        .unparsed
        .retain(|error| source_files.contains(error.file.as_str()));
    pair.own.unparsed.extend(model.unparsed.iter().cloned());
    pair.own.unparsed.sort();
    pair.own.unparsed.dedup();
    let mut unbound = pair.own.unbound_calls.clone();
    unbound.extend(pair.own.unqualified_calls.iter().cloned());
    let object_belongings = model.object_belongings();
    let mut snapshot = bsla_graph::merge(pair.own, &pair.lsp, model.projects, info, collisions);
    snapshot.subsystems = model.subsystems;
    snapshot.object_belongings = object_belongings;
    snapshot.normalize();
    (snapshot, unbound)
}

fn in_project(file: &str, project: &str) -> bool {
    project == "."
        || file
            .strip_prefix(project)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn project_names(model: &ProjectModel) -> BTreeSet<String> {
    model
        .projects
        .iter()
        .map(|p| p.name.clone())
        .chain(
            model
                .unparsed
                .iter()
                .filter_map(|u| crate::git::project_prefix(&u.file))
                .map(|p| if p.is_empty() { ".".into() } else { p.into() }),
        )
        .collect()
}

fn head_dirty(repo: &Repository, sha: Option<&str>, model: &ProjectModel) -> Result<bool> {
    let mut projects = project_names(model);
    if let Some(sha) = sha {
        projects.extend(crate::git::project_directories(&repo.files(sha)?));
    }
    repo.is_dirty(
        &projects
            .into_iter()
            .map(|p| if p == "." { String::new() } else { p })
            .collect::<Vec<_>>(),
    )
}

fn selected_model(
    root: &Path,
    settings: &Settings,
    masks: &[String],
) -> (ProjectModel, ProjectModel, Vec<String>) {
    let mut discovery_settings = settings.clone();
    discovery_settings.projects.exclude.clear();
    let all = bsla_model::load(root, &discovery_settings);
    let owners = project_names(&all);
    let mut model = if settings.projects.exclude.is_empty() {
        all.clone()
    } else {
        bsla_model::load(root, settings)
    };
    if !masks.is_empty() {
        let selected: BTreeSet<_> = owners
            .iter()
            .filter(|p| masks.iter().any(|m| Mask::new(m).matches(p)))
            .cloned()
            .collect();
        model.projects.retain(|p| selected.contains(&p.name));
        model.subsystems.retain(|s| selected.contains(&s.project));
        model.objects.retain(|o| selected.contains(&o.project));
        // A nested project takes precedence over the root for path ownership even when excluded.
        let belongs = |file: &str| {
            owners
                .iter()
                .filter(|p| in_project(file, p))
                .max_by_key(|p| p.len())
                .is_some_and(|p| selected.contains(p))
        };
        model.metadata_refs.retain(|r| belongs(&r.file));
        model.unparsed.retain(|u| belongs(&u.file));
    }
    let files: BTreeSet<_> = model
        .objects
        .iter()
        .flat_map(|o| o.module_files.iter().map(|f| &f.path))
        .collect();
    // Pass exact paths to the server because model patterns ignore case and excludePaths uses different syntax
    // from Mask.
    let mut excluded: Vec<_> = all
        .objects
        .iter()
        .flat_map(|o| &o.module_files)
        .filter(|f| !files.contains(&f.path))
        .map(|f| f.path.clone())
        .collect();
    excluded.extend(
        owners
            .iter()
            .filter(|p| {
                p.as_str() != "."
                    && !model
                        .projects
                        .iter()
                        .any(|selected| selected.name == **p || in_project(&selected.name, p))
            })
            .cloned(),
    );
    excluded.sort();
    excluded.dedup();
    (model, all, excluded)
}

fn revision_config(head: &Path, base: &Path, config: Option<&Path>) -> Option<PathBuf> {
    config.map(|p| {
        if p.is_absolute() {
            p.strip_prefix(head)
                .map_or_else(|_| p.to_owned(), |p| base.join(p))
        } else {
            base.join(p)
        }
    })
}

fn export_settings(
    repo: &Repository,
    sha: &str,
    head: &Path,
    base: &Path,
    config: Option<&Path>,
) -> Result<()> {
    let path = config.unwrap_or(Path::new("bsl-architect.toml"));
    let path = if path.is_absolute() {
        let Ok(path) = path.strip_prefix(head) else {
            return Ok(());
        };
        path
    } else {
        path
    };
    ensure!(
        !path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Configuration path escapes the revision root"
    );
    let relative = fs::rel_path("", path);
    if let Some(file) = repo.files(sha)?.into_iter().find(|f| f.path == relative) {
        ensure!(
            file.object_type == "blob" && file.mode != "120000",
            "Base configuration must be a regular file"
        );
        let output = repo
            .command()
            .args(["cat-file", "blob", &file.object_id])
            .output()
            .context("Could not read base settings from Git")?;
        ensure!(output.status.success(), "Git failed to read base settings");
        let text = String::from_utf8(output.stdout).context("Base configuration is not valid UTF-8")?;
        fs::write_text(base.join(path), &text)?;
    }
    Ok(())
}

fn lsp_settings(cfg: &LspConfig, settings: &Settings) -> LspConfig {
    LspConfig {
        jvm_args: settings.lsp.jvm_args.clone(),
        startup_timeout: Duration::from_secs(settings.lsp.startup_timeout_s),
        request_timeout: Duration::from_secs(settings.lsp.request_timeout_s),
        max_passes: settings.lsp.max_passes,
        pipeline: settings.lsp.pipeline,
        ..cfg.clone()
    }
}

fn collisions(model: &ProjectModel, all: &ProjectModel) -> BTreeSet<String> {
    // excludePaths does not isolate metadata. Compare models including excluded projects because the server may
    // see a namesake object in one of them.
    let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for object in &all.objects {
        let prefix = format!("{}:", object.project);
        for file in &object.module_files {
            // A project name can contain a colon. Use the model to locate the boundary.
            let owner = file.key.0.strip_prefix(&prefix).unwrap_or(&file.key.0);
            groups
                .entry(name::fold(owner))
                .or_default()
                .push(file.key.0.clone());
        }
    }
    let selected: BTreeSet<_> = model
        .objects
        .iter()
        .flat_map(|o| o.module_files.iter().map(|f| &f.key.0))
        .collect();
    groups
        .into_values()
        .filter(|group| group.len() > 1)
        .flatten()
        .filter(|key| selected.contains(key))
        .collect()
}

fn collect_runs(
    context: &ContextData<'_>,
    root: &Path,
    model: &ProjectModel,
    excluded: &[String],
    collisions: &BTreeSet<String>,
    label: &str,
    timings: &mut Timings,
) -> Result<(LspIndex, Vec<UnparsedFile>)> {
    let tests: Vec<_> = model
        .projects
        .iter()
        .filter(|p| p.role == ProjectRole::Test)
        .map(|p| {
            if p.name == "." {
                String::new()
            } else {
                p.name.clone()
            }
        })
        .collect();
    let mut prod = Vec::new();
    let mut full = Vec::new();
    let mut test_files = Vec::new();
    for object in &model.objects {
        let production = model
            .projects
            .iter()
            .any(|p| p.name == object.project && p.role == ProjectRole::Production);
        for file in &object.module_files {
            let request = ModuleRequest {
                key: file.key.clone(),
                rel_path: file.path.clone(),
            };
            if production {
                prod.push(request.clone());
            } else {
                // Exact paths also support a test project at the revision root.
                test_files.push(file.path.clone());
            }
            if !collisions.contains(&file.key.0) {
                full.push(request);
            }
        }
    }
    prod.sort_by(|a, b| a.key.cmp(&b.key));
    full.sort_by(|a, b| a.key.cmp(&b.key));
    let mut excludes = excluded.to_vec();
    excludes.extend(tests.iter().filter(|p| !p.is_empty()).cloned());
    excludes.extend(test_files.iter().cloned());
    if let Some(project) = workspace_project(model, Run::Production).filter(|project| *project != ".") {
        // excludePaths is relative to the workspace. Sibling projects already lie outside it.
        let prefix = format!("{project}/");
        excludes = excludes
            .iter()
            .filter_map(|p| p.strip_prefix(&prefix).map(str::to_owned))
            .collect();
    }
    let workspace = workspace_path(root, model, Run::Production);
    let tests_workspace = workspace_path(root, model, Run::Tests);
    let production_run = || collect_run(context, root, &workspace, &prod, &excludes, label, "production");
    let tests_run = || {
        if tests.is_empty() {
            Ok((None, Timings::default()))
        } else {
            collect_run(context, root, &tests_workspace, &full, excluded, label, "tests")
                .map(|(index, stats, timings)| (Some((index, stats)), timings))
        }
    };
    let (production_result, tests_result) = run_pair(context.jobs.limit > 1, production_run, tests_run);
    let (mut index, stats, production_timings) = production_result?;
    let (test_result, test_timings) = tests_result?;
    timings.extend(production_timings);
    timings.extend(test_timings);
    let mut unparsed = stats.unparsed;
    if let Some((test_index, stats)) = test_result {
        unparsed.extend(stats.unparsed);
        index = bsla_lsp::merge_runs(index, test_index, &test_files);
    }
    // Prevent server references from reintroducing files excluded from the model.
    let files: BTreeSet<_> = model
        .objects
        .iter()
        .flat_map(|o| o.module_files.iter().map(|f| f.path.as_str()))
        .collect();
    for sites in index.references.values_mut() {
        sites.retain(|site| files.contains(site.file.as_str()));
    }
    unparsed.sort();
    unparsed.dedup();
    Ok((index, unparsed))
}

fn collect_run(
    context: &ContextData<'_>,
    root: &Path,
    workspace: &Path,
    modules: &[ModuleRequest],
    excluded: &[String],
    revision: &str,
    run: &str,
) -> Result<(LspIndex, CollectStats, Timings)> {
    let mut cfg = context.cfg.clone();
    cfg.work_dir = cfg.work_dir.join(revision).join(run);
    let mut timings = Timings::default();
    let (index, stats) = if modules.is_empty() {
        (
            LspIndex {
                server_version: context.version.into(),
                references: BTreeMap::new(),
                symbols: BTreeMap::new(),
            },
            CollectStats::default(),
        )
    } else {
        let _permit = context.jobs.acquire();
        let started = Instant::now();
        let result = bsla_lsp::collect_excluding(&cfg, root, workspace, modules, excluded)?;
        timings.record(&format!("{revision}.lsp.{run}"), started);
        result
    };
    timings.0.entry(format!("{revision}.lsp.{run}")).or_insert(0.0);
    timings.lsp(&format!("{revision}.lsp.{run}"), &stats);
    Ok((index, stats, timings))
}

#[cfg(test)]
#[path = "../../bsla-report/examples/sample_report.rs"]
#[allow(dead_code)]
pub(crate) mod report_samples;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    };

    #[test]
    fn stale_cached_xml_model_diagnostics_are_replaced_by_fresh_model() {
        let root = tempfile::tempdir().unwrap();
        fs::write_text(root.path().join("П/src/Configuration/Configuration.mdo"), "<Configuration uuid=\"p\"><name>П</name><subsystems>Subsystem.Обмен</subsystems></Configuration>").unwrap();
        fs::write_text(root.path().join("П/src/Subsystems/Обмен.xml"), "<MetaDataObject><Subsystem uuid=\"s\"><Properties><Name>Обмен</Name></Properties></Subsystem></MetaDataObject>").unwrap();
        let model = bsla_model::load(root.path(), &Settings::default());
        assert_eq!(model.unparsed, []);
        let own = bsla_bsl::extract(root.path(), &model, &Settings::default());
        let info = Revision {
            label: "test".into(),
            ..Default::default()
        };
        let pair = CachedRevision {
            own,
            lsp: LspIndex {
                server_version: "test".into(),
                references: BTreeMap::new(),
                symbols: BTreeMap::new(),
            },
        };
        let fresh = merge_revision(pair.clone(), model.clone(), info.clone(), &BTreeSet::new()).0;
        let mut stale = pair;
        stale.own.unparsed.push(UnparsedFile {
            file: "П/src/Subsystems/Обмен/Обмен.mdo".into(),
            line: None,
            reason: "could not read metadata as UTF-8".into(),
        });
        let directory = tempfile::tempdir().unwrap();
        let cache = Cache::new(Some(directory.path()));
        let key = CacheKey::new(&"a".repeat(40), "test:cli-r5", "test", &Settings::default()).unwrap();
        cache.store(&key, false, &stale).unwrap();
        let cached = cache.load(&key, false).unwrap();
        assert_eq!(merge_revision(cached, model, info, &BTreeSet::new()).0, fresh);
    }

    #[test]
    fn fresh_model_diagnostics_and_owner_belonging_survive_source_cache_hit() {
        let root = tempfile::tempdir().unwrap();
        fs::write_text(root.path().join("Рабочий/src/Configuration/Configuration.mdo"), "<Configuration uuid=\"test\"><name>Рабочий</name><subsystems>Subsystem.Состав</subsystems><documents>Document.Типовой</documents></Configuration>").unwrap();
        fs::write_text(root.path().join("Рабочий/src/Subsystems/Состав/Состав.mdo"), "<Subsystem uuid=\"test\"><name>Состав</name>\n<content>Document.Нет</content><content>Document.Типовой</content></Subsystem>").unwrap();
        fs::write_text(root.path().join("Рабочий/src/Documents/Типовой/Типовой.mdo"), "<Document uuid=\"test\"><name>Типовой</name><objectBelonging>Adopted</objectBelonging><forms>Своя</forms></Document>").unwrap();
        fs::write_text(
            root.path()
                .join("Рабочий/src/Documents/Типовой/Forms/Своя/Своя.mdo"),
            "<Form uuid=\"test\"><name>Своя</name></Form>",
        )
        .unwrap();
        fs::write_text(
            root.path()
                .join("Рабочий/src/Documents/Типовой/Forms/Своя/Module.bsl"),
            "Процедура Проверить()\nКонецПроцедуры\n",
        )
        .unwrap();
        let settings = Settings::default();
        let model = bsla_model::load(root.path(), &settings);
        let diagnostic = UnparsedFile {
            file: "Рабочий/src/Subsystems/Состав/Состав.mdo".into(),
            line: Some(2),
            reason: "subsystem membership references missing object Document.Нет".into(),
        };
        assert_eq!(model.unparsed, std::slice::from_ref(&diagnostic));
        let mut own = bsla_bsl::extract(root.path(), &model, &settings);
        assert_eq!(own.modules.len(), 1);
        let lsp = LspIndex {
            server_version: "test".into(),
            references: BTreeMap::new(),
            symbols: own
                .modules
                .iter()
                .map(|m| {
                    (
                        m.key.0.clone(),
                        m.methods.iter().map(|m| m.name.clone()).collect(),
                    )
                })
                .collect(),
        };
        let info = Revision {
            sha: None,
            dirty: false,
            label: "test".into(),
        };
        let fresh = merge_revision(
            CachedRevision {
                own: own.clone(),
                lsp: lsp.clone(),
            },
            model.clone(),
            info.clone(),
            &BTreeSet::new(),
        )
        .0;
        own.unparsed.clear();
        let directory = tempfile::tempdir().unwrap();
        let cache = Cache::new(Some(directory.path()));
        let key = CacheKey::new(&"a".repeat(40), "test:cli-r5", "test", &settings).unwrap();
        cache.store(&key, false, &CachedRevision { own, lsp }).unwrap();
        let pair = cache.load(&key, false).unwrap();
        assert_eq!(pair.own.unparsed, vec![]);
        let cached = merge_revision(pair, model, info, &BTreeSet::new()).0;
        assert_eq!(cached, fresh);
        assert_eq!(cached.unparsed, [diagnostic]);
        assert_eq!(
            bsla_graph::components::object_placement(&cached, "Рабочий:Document.Нет").placement,
            Placement::None
        );
        assert_eq!(
            bsla_graph::components::report(&cached),
            ComponentsReport {
                coverage: SubsystemCoverage {
                    subsystems: 1,
                    components: 1,
                    modules: 1,
                    modules_in_own: 1,
                    modules_placed: 1,
                    ..Default::default()
                },
                placements: vec![],
                components: vec![ComponentMetrics {
                    key: ComponentKey::new("Рабочий", "Состав"),
                    objects: 1,
                    modules: 1,
                    lines: 2,
                    ..Default::default()
                }],
                ..Default::default()
            }
        );
    }

    #[test]
    fn coverage_summary_defines_empty_and_fractional_percentages() {
        assert_eq!(
            coverage_summary(&SubsystemCoverage::default()),
            "Subsystems: own 0, components 0, containers 0. Objects: 0 total, in own subsystems 0/0 (—), in components 0, only in containers 0, only in adopted subsystems 0, unassigned 0."
        );
        assert_eq!(
            coverage_summary(&SubsystemCoverage {
                objects: 3,
                objects_in_own: 2,
                objects_container_only: 2,
                objects_none: 1,
                ..Default::default()
            }),
            "Subsystems: own 0, components 0, containers 0. Objects: 3 total, in own subsystems 2/3 (66.7%), in components 0, only in containers 2, only in adopted subsystems 0, unassigned 1."
        );
    }

    fn collision_project(root: &Path, project: &str, name: &str, body: &str) {
        fs::write_text(
            root.join(format!("{project}/src/Configuration/Configuration.mdo")),
            &format!("<Configuration uuid=\"config\"><name>Конфигурация</name><commonModules>CommonModule.{name}</commonModules></Configuration>"),
        )
        .unwrap();
        let directory = root.join(format!("{project}/src/CommonModules/{name}"));
        fs::write_text(
            directory.join(format!("{name}.mdo")),
            &format!("<CommonModule uuid=\"module\"><name>{name}</name></CommonModule>"),
        )
        .unwrap();
        fs::write_text(directory.join("Module.bsl"), body).unwrap();
    }

    fn collision_snapshot(root: &Path) -> (Snapshot, BTreeSet<String>) {
        let mut settings = Settings::default();
        settings.projects.exclude = vec!["аРхИв/**".into()];
        let (model, all, _) = selected_model(root, &settings, &[]);
        assert_eq!(model.unparsed, vec![]);
        assert_eq!(all.unparsed, vec![]);
        let collisions = collisions(&model, &all);
        let own = bsla_bsl::extract(root, &model, &settings);
        // Empty references simulate missing LSP confirmation. Match symbols to isolate edge differences.
        let index = LspIndex {
            server_version: "test".into(),
            references: BTreeMap::new(),
            symbols: own
                .modules
                .iter()
                .map(|m| {
                    (
                        m.key.0.clone(),
                        m.methods.iter().map(|m| m.name.clone()).collect(),
                    )
                })
                .collect(),
        };
        (
            bsla_graph::merge(
                own,
                &index,
                model.projects,
                Revision {
                    sha: None,
                    dirty: true,
                    label: "test".into(),
                },
                &collisions,
            ),
            collisions,
        )
    }

    #[test]
    fn colons_in_project_names_do_not_hide_metadata_collisions() {
        let root = tempfile::tempdir().unwrap();
        let target = "Процедура Обработать() Экспорт\nКонецПроцедуры\n";
        collision_project(root.path(), "Рабочий", "Сервис", target);
        collision_project(root.path(), "Архив", "сЕрВиС", target);
        let mut settings = Settings::default();
        settings.projects.exclude = vec!["Архив/**".into()];
        let (model, all, _) = selected_model(root.path(), &settings, &[]);
        // Exercise the in-memory string model even on Windows, where directory names cannot contain a colon.
        for (production, archive) in [("Рабочий", "Архив:2025"), ("Рабочий:2026", "Архив:2025")]
        {
            let rename = |mut model: ProjectModel| {
                for object in &mut model.objects {
                    let renamed = if object.project == "Рабочий" {
                        production
                    } else {
                        archive
                    };
                    for file in &mut object.module_files {
                        file.key.0 =
                            file.key
                                .0
                                .replacen(&format!("{}:", object.project), &format!("{renamed}:"), 1);
                    }
                    object.project = renamed.into();
                }
                model
            };
            assert_eq!(
                collisions(&rename(model.clone()), &rename(all.clone())),
                BTreeSet::from([format!("{production}:CommonModule.Сервис")])
            );
        }
    }

    #[test]
    fn excluded_collision_explains_only_test_calls_to_matching_metadata_names() {
        let root = tempfile::tempdir().unwrap();
        let target = "Процедура Обработать() Экспорт\nКонецПроцедуры\n";
        collision_project(root.path(), "Рабочий", "Сервис", target);
        collision_project(root.path(), "Другой", "Уникальный", target);
        collision_project(root.path(), "Архив", "сЕрВиС", target);
        collision_project(
            root.path(),
            "yaxunit",
            "Проверки",
            "Процедура Запуск()\n Сервис.Обработать();\n Уникальный.Обработать();\nКонецПроцедуры\n",
        );
        collision_project(
            root.path(),
            "Клиент",
            "Вызовы",
            "Процедура Запуск()\n Сервис.Обработать();\nКонецПроцедуры\n",
        );
        let (snapshot, collisions) = collision_snapshot(root.path());
        // Case-insensitive (owner, part) matches collide. Keep the excluded target out of the query set and
        // snapshot.
        assert_eq!(collisions, BTreeSet::from(["Рабочий:CommonModule.Сервис".into()]));
        assert_eq!(
            snapshot
                .projects
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["yaxunit", "Другой", "Клиент", "Рабочий"]
        );
        assert_eq!(
            snapshot
                .modules
                .iter()
                .map(|m| m.key.0.as_str())
                .collect::<Vec<_>>(),
            [
                "yaxunit:CommonModule.Проверки",
                "Другой:CommonModule.Уникальный",
                "Клиент:CommonModule.Вызовы",
                "Рабочий:CommonModule.Сервис"
            ]
        );
        assert_eq!(snapshot.edges.len(), 3);
        assert_eq!(
            snapshot
                .discrepancies
                .iter()
                .map(|d| (
                    d.file.as_str(),
                    d.line,
                    &d.kind,
                    d.target_module.as_deref(),
                    d.explained.as_deref()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "yaxunit/src/CommonModules/Проверки/Module.bsl",
                    2,
                    &DiscrepancyKind::OwnOnly,
                    Some("Рабочий:CommonModule.Сервис"),
                    Some("test-collision")
                ),
                (
                    "yaxunit/src/CommonModules/Проверки/Module.bsl",
                    3,
                    &DiscrepancyKind::OwnOnly,
                    Some("Другой:CommonModule.Уникальный"),
                    None
                ),
                (
                    "Клиент/src/CommonModules/Вызовы/Module.bsl",
                    2,
                    &DiscrepancyKind::OwnOnly,
                    Some("Рабочий:CommonModule.Сервис"),
                    None
                ),
            ]
        );
    }

    #[test]
    fn excluded_project_without_matching_names_does_not_change_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let target = "Процедура Обработать() Экспорт\nКонецПроцедуры\n";
        collision_project(root.path(), "Рабочий", "Сервис", target);
        collision_project(
            root.path(),
            "yaxunit",
            "Проверки",
            "Процедура Запуск()\n Сервис.Обработать();\nКонецПроцедуры\n",
        );
        let (before, before_collisions) = collision_snapshot(root.path());
        collision_project(root.path(), "Архив", "БезСовпадений", target);
        let (after, after_collisions) = collision_snapshot(root.path());
        assert_eq!(before_collisions, BTreeSet::new());
        assert_eq!(after_collisions, BTreeSet::new());
        assert_eq!(after, before);
        assert_eq!(
            after
                .discrepancies
                .iter()
                .map(|d| (&d.kind, d.line, d.explained.as_deref()))
                .collect::<Vec<_>>(),
            [(&DiscrepancyKind::OwnOnly, 2, None)]
        );
    }

    #[test]
    fn excluded_collisions_include_other_module_kinds_and_distinguish_parts() {
        let root = tempfile::tempdir().unwrap();
        let objects = [
            (
                "commonForms",
                "CommonForms",
                "CommonForm",
                "Форма",
                "Module.bsl",
                None,
            ),
            (
                "commonCommands",
                "CommonCommands",
                "CommonCommand",
                "Команда",
                "CommandModule.bsl",
                None,
            ),
            (
                "documents",
                "Documents",
                "Document",
                "Заказ",
                "ManagerModule.bsl",
                Some("ManagerModule"),
            ),
            (
                "informationRegisters",
                "InformationRegisters",
                "InformationRegister",
                "Сведения",
                "RecordSetModule.bsl",
                Some("RecordSetModule"),
            ),
            (
                "constants",
                "Constants",
                "Constant",
                "Значение",
                "ValueManagerModule.bsl",
                Some("ValueManagerModule"),
            ),
        ];
        for project in ["Рабочий", "Архив"] {
            let mut configuration = String::from("<Configuration uuid=\"config\"><name>Конфигурация</name>");
            for (tag, directory, kind, name, filename, _) in objects {
                configuration.push_str(&format!("<{tag}>{kind}.{name}</{tag}>"));
                let path = root.path().join(format!("{project}/src/{directory}/{name}"));
                fs::write_text(
                    path.join(format!("{name}.mdo")),
                    &format!("<{kind} uuid=\"object\"><name>{name}</name></{kind}>"),
                )
                .unwrap();
                fs::write_text(path.join(filename), "").unwrap();
            }
            configuration.push_str("</Configuration>");
            fs::write_text(
                root.path()
                    .join(format!("{project}/src/Configuration/Configuration.mdo")),
                &configuration,
            )
            .unwrap();
        }
        // A different part of the same owner does not collide.
        fs::write_text(
            root.path().join("Рабочий/src/Documents/Заказ/ObjectModule.bsl"),
            "",
        )
        .unwrap();
        let mut settings = Settings::default();
        settings.projects.exclude = vec!["Архив/**".into()];
        let (model, all, _) = selected_model(root.path(), &settings, &[]);
        assert_eq!(model.unparsed, vec![]);
        assert_eq!(all.unparsed, vec![]);
        assert_eq!(
            model.objects.iter().map(|o| o.module_files.len()).sum::<usize>(),
            6
        );
        assert_eq!(
            collisions(&model, &all),
            objects
                .iter()
                .map(|(_, _, kind, name, _, part)| ModuleKey::new(
                    "Рабочий",
                    &format!("{kind}.{name}"),
                    *part
                )
                .0)
                .collect()
        );
    }

    #[test]
    fn report_rendering_applies_cli_format_and_unicode_limit_in_all_modes() {
        use clap::Parser;
        for mut report in [
            report_samples::project_report(),
            report_samples::diff_report(),
            report_samples::query_report(),
        ] {
            report.findings = (0..500)
                .map(|_| Finding {
                    rule: "ce".into(),
                    level: Level::Warn,
                    message: "Outgoing coupling exceeds the threshold in Résumé. ".repeat(10),
                    ..Default::default()
                })
                .collect();
            let Command::Analyze(mut common) =
                Cli::try_parse_from(["bsl-architect", "analyze"]).unwrap().command
            else {
                panic!("Expected analyze")
            };
            let compact = report_json(&report, &common);
            assert_eq!(compact.lines().count(), 1);
            let default_comment = report_comment(&report, &common);
            assert!(default_comment.chars().count() <= 60_000);
            assert!(default_comment.contains("see the full architecture map"));
            common.pretty_json = true;
            let pretty = report_json(&report, &common);
            assert!(pretty.starts_with(&format!(
                "{{\n  \"schema_version\": \"{}\",",
                bsla_core::SCHEMA_VERSION
            )));
            assert_eq!(
                serde_json::from_str::<Report>(&compact).unwrap(),
                serde_json::from_str::<Report>(&pretty).unwrap()
            );
            common.comment_max_chars = 4000;
            let limited = report_comment(&report, &common);
            assert!(limited.chars().count() <= 4000);
            assert!(limited.starts_with(bsla_report::COMMENT_MARKER));
            assert!(limited.contains("see the full architecture map"));
        }
    }

    #[test]
    fn shared_lsp_limit_allows_exactly_the_requested_number_of_concurrent_runs() {
        for limit in [1, 2, 4] {
            let jobs = LspJobs::new(limit);
            let active = AtomicU32::new(0);
            let maximum = AtomicU32::new(0);
            let (entered, events) = mpsc::channel();
            std::thread::scope(|scope| {
                let (release, mut receivers): (Vec<_>, Vec<_>) = (0..4).map(|_| mpsc::channel()).unzip();
                let fourth = receivers.pop().unwrap();
                let third = receivers.pop().unwrap();
                let second = receivers.pop().unwrap();
                let first = receivers.pop().unwrap();
                let operation = |id, receive: mpsc::Receiver<()>| {
                    let _permit = jobs.acquire();
                    let count = active.fetch_add(1, Ordering::SeqCst) + 1;
                    maximum.fetch_max(count, Ordering::SeqCst);
                    entered.send(id).unwrap();
                    receive.recv_timeout(Duration::from_secs(60)).unwrap();
                    active.fetch_sub(1, Ordering::SeqCst);
                };
                scope.spawn(move || {
                    // Match the nesting in diff with two runs per revision for two revisions.
                    run_pair(
                        limit > 1,
                        || run_pair(limit > 1, || operation(0, first), || operation(1, second)),
                        || run_pair(limit > 1, || operation(2, third), || operation(3, fourth)),
                    );
                });
                for _ in 0..4 / limit {
                    let batch: Vec<_> = (0..limit)
                        .map(|_| events.recv_timeout(Duration::from_secs(30)).unwrap())
                        .collect();
                    assert_eq!(active.load(Ordering::SeqCst), limit);
                    assert_eq!(
                        events.recv_timeout(Duration::from_millis(50)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    );
                    for id in batch {
                        release[id].send(()).unwrap();
                    }
                }
            });
            assert_eq!(maximum.load(Ordering::SeqCst), limit);
            assert_eq!(active.load(Ordering::SeqCst), 0);
        }
    }

    #[test]
    fn panic_returns_the_lsp_permit_to_waiting_runs() {
        let jobs = LspJobs::new(1);
        let result = std::panic::catch_unwind(|| {
            let _permit = jobs.acquire();
            panic!("check process release");
        });
        assert!(result.is_err());
        assert_eq!(*jobs.available.lock().unwrap(), 1);
        let _permit = jobs.acquire();
        assert_eq!(*jobs.available.lock().unwrap(), 0);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod comment_limit_tests {
    use super::*;
    use clap::Parser;
    #[test]
    fn complete_comment_references_have_consistent_evaluated_findings_and_checks() {
        let reports: std::collections::BTreeMap<String, Report> = serde_json::from_str(include_str!(
            "../../bsla-report/tests/fixtures/reference-reports.json"
        ))
        .unwrap();
        assert_eq!(
            reports.keys().map(String::as_str).collect::<Vec<_>>(),
            vec!["clean", "info", "partial", "warnings"]
        );
        for (name, report) in reports {
            let evaluated = bsla_rules::evaluate(&bsla_rules::RuleInput {
                history: None,
                history_changed_modules: None,
                head: &report.head,
                head_metrics: &report.head_metrics,
                base: Some((
                    report.base.as_ref().unwrap(),
                    report.base_metrics.as_ref().unwrap(),
                )),
                diff: report.diff.as_ref(),
                settings: &report.settings.effective,
            });
            assert_eq!(evaluated.findings, report.findings, "{name}");
            assert_eq!(evaluated.checks, report.checks, "{name}");
            let decision = bsla_rules::decide(&evaluated.findings, report.run_mode);
            assert_eq!(decision.code, report.summary.exit_code, "{name}");
            assert_eq!(decision.reason, report.summary.exit_reason, "{name}");
        }
    }
    #[test]
    fn project_backticks_keep_rule_table_and_export_suppression_labels_intact() {
        for (project, quoted) in [
            ("ERP`Тест", "<code>ERP&#96;Тест&#58; Заплаты</code>"),
            ("ERP``Тест", "<code>ERP&#96;&#96;Тест&#58; Заплаты</code>"),
            ("`ERP`", "<code>&#96;ERP&#96;&#58; Заплаты</code>"),
        ] {
            let source = include_str!("../../bsla-report/tests/fixtures/reference-reports.json")
                .replace("Расширение", project);
            let mut reports: std::collections::BTreeMap<String, Report> =
                serde_json::from_str(&source).unwrap();
            let mut report = reports.remove("warnings").unwrap();
            let mut other_project = report.head.projects[0].clone();
            other_project.name = "Соседний".into();
            report.head.projects.push(other_project);
            let target = report.head.modules[0].key.clone();
            let mut caller = report.head.modules[0].clone();
            caller.key = ModuleKey::new(project, "CommonModule.Клиент", None);
            caller.owner = "CommonModule.Клиент".into();
            caller.name = "Клиент".into();
            caller.path = format!("{project}/src/CommonModules/Клиент/Module.bsl");
            report.head.modules.push(caller.clone());
            let site = SiteRef {
                file: caller.path.clone(),
                line: 20,
            };
            let diff = report.diff.as_mut().unwrap();
            diff.removed_calls = vec![RemovedCall {
                kind: RemovedKind::Method,
                module: "Заплаты".into(),
                method: "Удалённый".into(),
                file: caller.path,
                line: 20,
                from_module: caller.key,
                from_method: Some("Запуск".into()),
                ..Default::default()
            }];
            diff.exports_changed = vec![ExportChange {
                module: target.clone(),
                method: "Удалённый".into(),
                change: ExportChangeKind::Removed,
                callers_base: vec![site.clone()],
                callers_head: vec![site],

                compatibility: Compatibility::Incompatible,
                ..Default::default()
            }];
            for level in report.settings.effective.rules.values_mut() {
                *level = RuleLevel::Off;
            }
            for (rule, level) in [
                ("module-size", RuleLevel::Warn),
                ("removed-call", RuleLevel::Warn),
                ("export-changed", RuleLevel::Info),
            ] {
                report.settings.effective.rules.insert(rule.into(), level);
            }
            let evaluated = bsla_rules::evaluate(&bsla_rules::RuleInput {
                history: None,
                history_changed_modules: None,
                head: &report.head,
                head_metrics: &report.head_metrics,
                base: Some((
                    report.base.as_ref().unwrap(),
                    report.base_metrics.as_ref().unwrap(),
                )),
                diff: report.diff.as_ref(),
                settings: &report.settings.effective,
            });
            report.findings = evaluated.findings;
            report.checks = evaluated.checks;
            assert_eq!(report.findings.len(), 3);
            let out = bsla_report::render_comment(
                &report,
                &bsla_report::CommentOptions {
                    artifacts_url: None,
                    max_chars: 60_000,
                },
            );
            assert_eq!(
                out.lines().find(|line| line.starts_with("- 🟡 ")),
                Some(
                    format!("- 🟡 {quoted} grew from 5 to 1001 lines, exceeding the threshold of 1000.")
                        .as_str()
                ),
                "{out}"
            );
            assert!(out.contains(&format!("| {quoted} | changed |")), "{out}");
            assert!(!out.contains("Exported method"), "{out}");
            assert!(!out.contains("For information"));
            assert!(out.contains("Findings to check: 2**"));
            assert_eq!(
                report
                    .findings
                    .iter()
                    .filter(|f| f.rule == "export-changed")
                    .count(),
                1
            );
        }
    }
    #[test]
    fn rejects_comment_limit_below_four_thousand_before_opening_repository() {
        for limit in ["0", "1", "3999"] {
            let args =
                Cli::try_parse_from(["bsl-architect", "analyze", "--comment-max-chars", limit]).unwrap();
            assert_eq!(
                run(args.command).unwrap_err().to_string(),
                "--comment-max-chars: minimum value is 4000"
            );
        }
    }
}

#[cfg(test)]
mod decimal_text_tests {
    use super::*;
    #[test]
    fn duration_uses_decimal_point_and_timings_remain_json_numbers() -> Result<(), serde_json::Error> {
        assert_eq!(duration_text("Analysis", 0.125), "Analysis: 0.125 s");
        assert_eq!(duration_text("Analysis", 0.0), "Analysis: 0.000 s");
        let mut timings = Timings::default();
        timings.duration("Analysis", Duration::from_millis(125));
        assert_eq!(serde_json::to_value(timings)?["Analysis"], 0.125);
        Ok(())
    }
}
