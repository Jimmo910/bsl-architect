//! Each BSL LS workspace may contain at most one main configuration.
//!
//! BSL LS 1.1.0-rc.10 builds workspace metadata with mdclasses 0.21 (`MDClasses.createSolution`). It merges all
//! extensions but picks the first main configuration in filesystem traversal order. The server silently drops
//! references to modules in other main configurations. Reject such runs to avoid incomplete reports.
use anyhow::{Result, bail};
use bsla_core::{Project, ProjectModel, ProjectRole};
use std::path::{Path, PathBuf};

/// A BSL LS run with its own workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Run {
    /// Production code uses the sole production project directory or the revision root if there are several.
    Production,
    /// Tests always use the revision root. Exact paths exclude test projects from the workspace.
    Tests,
}

impl Run {
    /// Run label for error messages.
    const fn label(self) -> &'static str {
        match self {
            Self::Production => "production code",
            Self::Tests => "tests",
        }
    }
}

/// Directory of the sole production project, or `None` for the revision root when there are several.
pub(crate) fn production_project(model: &ProjectModel) -> Option<&str> {
    let mut production = model
        .projects
        .iter()
        .filter(|project| project.role == ProjectRole::Production);
    match (production.next(), production.next()) {
        (Some(project), None) => Some(project.name.as_str()),
        _ => None,
    }
}

/// Project whose directory serves as the workspace, or `None` for the revision root. Both startup
/// (`workspace_path`) and validation (`workspace_name`) use this rule.
pub(crate) fn workspace_project(model: &ProjectModel, run: Run) -> Option<&str> {
    match run {
        Run::Production => production_project(model),
        Run::Tests => None,
    }
}

/// Workspace relative to the revision root. A dot denotes the root itself.
pub(crate) fn workspace_name(model: &ProjectModel, run: Run) -> &str {
    workspace_project(model, run).unwrap_or(".")
}

/// Workspace directory on disk.
pub(crate) fn workspace_path(root: &Path, model: &ProjectModel, run: Run) -> PathBuf {
    workspace_project(model, run).map_or_else(|| root.to_owned(), |project| root.join(project))
}

/// Validate both runs before starting the server. `model` holds selected projects. `all` includes even projects
/// excluded by settings or --project because the server sees them too.
pub(crate) fn ensure_runs(model: &ProjectModel, all: &ProjectModel) -> Result<()> {
    for (run, role) in [
        (Run::Production, ProjectRole::Production),
        (Run::Tests, ProjectRole::Test),
    ] {
        if model.projects.iter().any(|project| project.role == role) {
            ensure_single_base(&all.projects, workspace_name(model, run), run.label())?;
        }
    }
    Ok(())
}

/// Check whether the workspace contains the project directory. Both paths are relative to the revision root,
/// denoted by a dot.
fn inside(project: &str, workspace: &str) -> bool {
    workspace == "."
        || project == workspace
        || project
            .strip_prefix(workspace)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Reject a workspace with multiple main configurations for `run`.
fn ensure_single_base(projects: &[Project], workspace: &str, run: &str) -> Result<()> {
    let bases: Vec<_> = projects
        .iter()
        .filter(|project| !project.is_extension && inside(&project.name, workspace))
        .map(|project| format!("\"{}\"", project.name))
        .collect();
    if bases.len() > 1 {
        bail!(
            "BSL LS workspace (run \"{run}\") contains multiple main configurations: {}. \
             The server picks one in filesystem order and silently drops \
             references to modules in the others. Keep one main configuration in the repository \
             and convert the other projects to extensions.",
            bases.join(", ")
        );
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use bsla_core::{Settings, fs};

    const BASE: &str = "<Configuration uuid=\"{name}\"><name>{name}</name></Configuration>";
    const EXTENSION: &str = "<Configuration uuid=\"{name}\"><name>{name}</name>\
        <configurationExtensionPurpose>AddOn</configurationExtensionPurpose></Configuration>";

    /// Build a revision from (project directory, Configuration.mdo template) pairs. Apply `exclude` patterns and
    /// return both selected and unfiltered models.
    fn load(layout: &[(&str, &str)], exclude: &[&str]) -> (ProjectModel, ProjectModel) {
        let root = tempfile::tempdir().unwrap();
        for (directory, template) in layout {
            let path = if *directory == "." {
                root.path().join("src/Configuration/Configuration.mdo")
            } else {
                root.path()
                    .join(directory)
                    .join("src/Configuration/Configuration.mdo")
            };
            fs::write_text(path, &template.replace("{name}", directory)).unwrap();
        }
        let mut settings = Settings::default();
        settings.projects.exclude = exclude.iter().map(|mask| (*mask).to_owned()).collect();
        let all = bsla_model::load(root.path(), &Settings::default());
        (bsla_model::load(root.path(), &settings), all)
    }

    fn outcome(model: &ProjectModel, all: &ProjectModel) -> Result<(), String> {
        ensure_runs(model, all).map_err(|error| error.to_string())
    }

    fn refusal(run: &str, names: &str) -> Result<(), String> {
        Err(format!(
            "BSL LS workspace (run \"{run}\") contains multiple main configurations: {names}. \
             The server picks one in filesystem order and silently drops \
             references to modules in the others. Keep one main configuration in the repository \
             and convert the other projects to extensions."
        ))
    }

    #[test]
    fn production_workspace_is_the_single_production_project_otherwise_revision_root() {
        let (one, _) = load(&[("Рабочий", EXTENSION), ("yaxunit", EXTENSION)], &[]);
        assert_eq!(production_project(&one), Some("Рабочий"));
        let (root, _) = load(&[(".", EXTENSION), ("yaxunit", EXTENSION)], &[]);
        assert_eq!(production_project(&root), Some("."));
        let (two, _) = load(&[("Рабочий", EXTENSION), ("Доп", EXTENSION)], &[]);
        assert_eq!(production_project(&two), None);
        let (tests_only, _) = load(&[("yaxunit", EXTENSION)], &[]);
        assert_eq!(production_project(&tests_only), None);
    }

    #[test]
    fn run_workspace_is_one_function_for_the_start_and_the_check() {
        let root = Path::new("/revision");
        // With one production project and one test project, production uses its project directory and tests use
        // the root.
        let (model, _) = load(&[("Рабочий", EXTENSION), ("yaxunit", EXTENSION)], &[]);
        assert_eq!(workspace_name(&model, Run::Production), "Рабочий");
        assert_eq!(
            workspace_path(root, &model, Run::Production),
            root.join("Рабочий")
        );
        assert_eq!(workspace_name(&model, Run::Tests), ".");
        assert_eq!(workspace_path(root, &model, Run::Tests), root);
        // Multiple production projects share the revision root for the production run.
        let (model, _) = load(&[("Рабочий", EXTENSION), ("Доп", EXTENSION)], &[]);
        assert_eq!(workspace_name(&model, Run::Production), ".");
        assert_eq!(workspace_path(root, &model, Run::Production), root);
        assert_eq!(workspace_name(&model, Run::Tests), ".");
        assert_eq!(workspace_path(root, &model, Run::Tests), root);
        // Run label in the error message.
        assert_eq!(Run::Production.label(), "production code");
        assert_eq!(Run::Tests.label(), "tests");
    }

    #[test]
    fn extension_layouts_and_a_single_base_configuration_run_without_refusal() {
        // Two EDT extensions, one for production and one for tests.
        let (model, all) = load(&[("DEMOEXT", EXTENSION), ("yaxunit", EXTENSION)], &[]);
        assert_eq!(
            all.projects
                .iter()
                .map(|p| (p.name.as_str(), p.role.clone(), p.is_extension))
                .collect::<Vec<_>>(),
            vec![
                ("DEMOEXT", ProjectRole::Production, true),
                ("yaxunit", ProjectRole::Test, true)
            ]
        );
        assert_eq!(outcome(&model, &all), Ok(()));
        // A single main configuration with extensions gives the workspace an unambiguous base.
        let (model, all) = load(
            &[("Рабочий", BASE), ("yaxunit", EXTENSION), ("Доп", EXTENSION)],
            &[],
        );
        assert_eq!(outcome(&model, &all), Ok(()));
    }

    #[test]
    fn two_base_configurations_refuse_the_tests_run_over_the_revision_root() {
        // The sole production project uses its own directory. The test run sees both main configurations.
        let (model, all) = load(&[("Рабочий", BASE), ("yaxunit", BASE)], &[]);
        assert_eq!(
            outcome(&model, &all),
            refusal("tests", "\"yaxunit\", \"Рабочий\"")
        );
        // Without test projects, two production projects share the revision directory for the production run.
        let (model, all) = load(&[("Рабочий", BASE), ("Доп", BASE)], &[]);
        assert_eq!(
            outcome(&model, &all),
            refusal("production code", "\"Доп\", \"Рабочий\"")
        );
    }

    #[test]
    fn only_configurations_inside_the_run_workspace_count() {
        // A nested test project falls inside the root project's production workspace.
        let (model, all) = load(&[(".", BASE), ("yaxunit", BASE)], &[]);
        assert_eq!(
            outcome(&model, &all),
            refusal("production code", "\".\", \"yaxunit\"")
        );
        // A project nested in the sole production project directory.
        let (model, all) = load(&[("Рабочий", BASE), ("Рабочий/yaxunit", BASE)], &[]);
        assert_eq!(
            outcome(&model, &all),
            refusal("production code", "\"Рабочий\", \"Рабочий/yaxunit\"")
        );
        // A directory with the same name prefix is a sibling here.
        let projects = load(&[("Рабочий", BASE), ("Рабочий2", BASE)], &[]).1.projects;
        assert_eq!(
            ensure_single_base(&projects, "Рабочий", "production code").map_err(|error| error.to_string()),
            Ok(())
        );
    }

    #[test]
    fn excluded_projects_still_count_because_the_server_sees_them() {
        let (model, all) = load(
            &[("Рабочий", BASE), ("yaxunit", EXTENSION), ("Архив", BASE)],
            &["Архив"],
        );
        assert_eq!(
            model.projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            vec!["yaxunit", "Рабочий"]
        );
        assert_eq!(outcome(&model, &all), refusal("tests", "\"Архив\", \"Рабочий\""));
    }
}
