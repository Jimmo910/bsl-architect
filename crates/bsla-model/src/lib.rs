#![forbid(unsafe_code)]
//! Discover EDT projects and load metadata into a deterministic model.
//!
//! Represent embedded forms and commands as separate `MdObject` values. Use "<owner kind>.<owner name>/Form" or
//! ".../Command" for `kind` and the child's own name for `name`. UUID and ownership belong to the child. The file
//! key retains the owner and the "Form.<name>" or "Command.<name>" part.

mod subsystem_xml;
mod xml;

use bsla_core::{
    Belonging, CommonModuleProps, MdObject, MetadataRef, ModuleFile, ModuleKey, ModuleKind, Project,
    ProjectModel, ProjectRole, Settings, Subsystem, UnparsedFile, fs, mask::Mask, name,
};
use rayon::prelude::*;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Mutex,
};
use walkdir::WalkDir;
use xml::Definition;

/// Find EDT projects up to three directories deep and read their metadata. Record per-file errors in `unparsed`
/// and continue.
pub fn load(root: &Path, settings: &Settings) -> ProjectModel {
    let root_path = fs::extended(root);
    let root = root_path.as_path();
    let mut model = ProjectModel {
        projects: vec![],
        subsystems: vec![],
        objects: vec![],
        metadata_refs: vec![],
        unparsed: vec![],
    };
    let mut subsystem_sources = Vec::new();
    let mut subsystem_uuids = BTreeMap::new();
    let mut excluded_objects = BTreeSet::new();
    let excludes: Vec<_> = settings
        .projects
        .exclude
        .iter()
        .map(|mask| Mask::new(mask))
        .collect();
    let tests: Vec<_> = settings
        .projects
        .test_masks
        .iter()
        .map(|mask| Mask::new(mask))
        .collect();
    let mut locations = Vec::new();
    for entry in WalkDir::new(fs::extended(root))
        .max_depth(3)
        .into_iter()
        .filter_entry(|entry| !excluded(root, entry.path(), &excludes))
    {
        match entry {
            Ok(entry) if entry.file_type().is_dir() => {
                let config = entry.path().join("src/Configuration/Configuration.mdo");
                if !excluded(root, &config, &excludes) && config.is_file() {
                    locations.push((entry.into_path(), config));
                }
            }
            Ok(_) => {}
            Err(error) => model.unparsed.push(walk_error(root, &error)),
        }
    }
    locations.sort();
    for (directory, config) in &locations {
        let project_name = fs::rel_path(root, directory);
        let project_name = if project_name.is_empty() {
            ".".to_string()
        } else {
            project_name
        };
        let data = match xml::read(root, config) {
            Ok(data) if data.kind == "Configuration" => data,
            Ok(_) => {
                model
                    .unparsed
                    .push(problem(root, config, "expected a Configuration object"));
                continue;
            }
            Err(error) => {
                model.unparsed.push(error);
                continue;
            }
        };
        model.projects.push(Project {
            name: project_name.clone(),
            role: if tests
                .iter()
                .any(|mask| mask.matches(&directory.file_name().unwrap_or_default().to_string_lossy()))
            {
                ProjectRole::Test
            } else {
                ProjectRole::Production
            },
            configuration_name: field(&data, "name").into(),
            uuid: data.uuid.clone(),
            is_extension: data.fields.contains_key("extension")
                || data.fields.contains_key("configurationExtensionPurpose"),
            name_prefix: data
                .fields
                .get("namePrefix")
                .filter(|value| !value.is_empty())
                .cloned(),
        });
        let src = directory.join("src");
        let context = ObjectContext {
            root,
            project: &project_name,
            excludes: &excludes,
            paths: RefCell::default(),
        };
        let mut pending = vec![(config.clone(), data)];
        let mut subsystem_paths = BTreeMap::<PathBuf, String>::new();
        let mut visited = BTreeSet::from([config.clone()]);
        while !pending.is_empty() {
            let mut next = Vec::new();
            for (path, data) in pending {
                let base = if data.kind == "Configuration" {
                    src.clone()
                } else if data.kind == "Subsystem" && xml::is_configurator_xml(&path) {
                    path.with_extension("")
                } else {
                    path.parent().unwrap_or(&src).to_path_buf()
                };
                let mut object_subsystem_path = None;
                if data.kind == "Subsystem" {
                    let source = fs::rel_path(root, &path);
                    let previous = subsystem_uuids.insert(
                        (project_name.clone(), data.uuid.to_ascii_lowercase()),
                        source.clone(),
                    );
                    if let Some(previous) = previous {
                        // Discovery and selection may read the same files. Log each file pair once per run.
                        type WarningKey = (PathBuf, String, String, String);
                        static REPORTED: Mutex<BTreeSet<WarningKey>> = Mutex::new(BTreeSet::new());
                        let (first, second) = if previous < source {
                            (previous, source)
                        } else {
                            (source, previous)
                        };
                        let mut reported = REPORTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        if reported.insert((
                            root.to_path_buf(),
                            data.uuid.to_ascii_lowercase(),
                            first.clone(),
                            second.clone(),
                        )) {
                            eprintln!(
                                "Warning: duplicate subsystem UUID in files \"{first}\" and \"{second}\". Matching by key only."
                            );
                        }
                    }
                    let subsystem_name = name::nfc(field(&data, "name"));
                    let parent = base
                        .parent()
                        .and_then(Path::parent)
                        .and_then(|directory| subsystem_paths.get(directory))
                        .cloned();
                    let subsystem_path = parent.as_ref().map_or_else(
                        || subsystem_name.clone(),
                        |parent| format!("{parent}/{subsystem_name}"),
                    );
                    subsystem_paths.insert(base.clone(), subsystem_path.clone());
                    object_subsystem_path = Some(subsystem_path.clone());
                    let mut content: Vec<String> =
                        data.content.iter().map(|(_, value)| name::nfc(value)).collect();
                    content.sort();
                    content.dedup();
                    model.subsystems.push(Subsystem {
                        uuid: data.uuid.clone(),
                        project: project_name.clone(),
                        path: subsystem_path,
                        name: subsystem_name,
                        parent,
                        belonging: belonging(&data),
                        content,
                        in_command_interface: field(&data, "includeInCommandInterface") == "true",
                    });
                    subsystem_sources.push((
                        project_name.clone(),
                        fs::rel_path(root, &path),
                        data.content.clone(),
                    ));
                }
                for (collection, reference) in &data.references {
                    let reference_parts = reference.split_once('.').or_else(|| {
                        (data.kind == "Subsystem" && collection == "subsystems")
                            .then_some(("Subsystem", reference.as_str()))
                    });
                    let Some((kind, object_name)) = reference_parts else {
                        model
                            .unparsed
                            .push(problem(root, &path, "invalid metadata object reference"));
                        continue;
                    };
                    if !safe_name(object_name) || kind.is_empty() || object_name.contains('.') {
                        model
                            .unparsed
                            .push(problem(root, &path, "invalid metadata object reference"));
                        continue;
                    }
                    let Some(collection_directory) = xml::collection(collection) else {
                        continue;
                    };
                    if xml::collection_kind(collection) != Some(kind) {
                        model.unparsed.push(problem(
                            root,
                            &path,
                            "object kind does not match the collection",
                        ));
                        continue;
                    }
                    let mut target = resolve_path(
                        &context,
                        &base,
                        &[collection_directory, object_name, &format!("{object_name}.mdo")],
                    );
                    if kind == "Subsystem" && !target.is_file() {
                        let xml_target = resolve_path(
                            &context,
                            &base,
                            &[collection_directory, &format!("{object_name}.xml")],
                        );
                        if xml_target.is_file() {
                            target = xml_target;
                        }
                    }
                    if excluded(root, &target, &excludes) {
                        excluded_objects.insert((project_name.clone(), name::fold(&name::nfc(reference))));
                        continue;
                    }
                    if visited.insert(target.clone()) {
                        next.push((target, kind.to_string(), object_name.to_string()));
                    }
                }
                append_object(
                    &context,
                    &path,
                    data,
                    None,
                    object_subsystem_path.as_deref(),
                    &mut model,
                );
            }
            pending = next
                .par_iter()
                .map(|(path, kind, object_name)| {
                    let data = xml::read(root, path).and_then(|data| {
                        if data.kind == *kind
                            && name::eq(&name::nfc(field(&data, "name")), &name::nfc(object_name))
                        {
                            Ok(data)
                        } else {
                            Err(problem(
                                root,
                                path,
                                "object name or kind does not match the reference",
                            ))
                        }
                    });
                    (path.clone(), data)
                })
                .collect::<Vec<_>>()
                .into_iter()
                .filter_map(|(path, result)| match result {
                    Ok(data) => Some((path, data)),
                    Err(error) => {
                        model.unparsed.push(error);
                        None
                    }
                })
                .collect();
        }
    }
    let bound: BTreeSet<_> = model
        .objects
        .iter()
        .flat_map(|object| object.module_files.iter().map(|file| file.path.clone()))
        .collect();
    // Inventory all projects after reading them, including damaged projects.
    for (directory, _) in &locations {
        let src = directory.join("src");
        for entry in WalkDir::new(fs::extended(&src))
            .into_iter()
            .filter_entry(|entry| {
                !excluded(root, entry.path(), &excludes)
                    && !locations
                        .iter()
                        .any(|(other, _)| other != directory && entry.path() == other)
            })
        {
            match entry {
                Ok(entry)
                    if entry.file_type().is_file()
                        && entry
                            .path()
                            .extension()
                            .is_some_and(|extension| extension == "bsl") =>
                {
                    if !bound.contains(&fs::rel_path(root, entry.path())) {
                        model.unparsed.push(problem(
                            root,
                            entry.path(),
                            "module is not linked to a metadata object",
                        ));
                    }
                }
                Ok(_) => {}
                Err(error) => model.unparsed.push(walk_error(root, &error)),
            }
        }
    }
    model.projects.sort();
    let mut known: BTreeSet<_> = model
        .objects
        .iter()
        .map(|object| {
            (
                object.project.clone(),
                name::fold(&name::nfc(&format!("{}.{}", object.kind, object.name))),
            )
        })
        .collect();
    known.extend(excluded_objects);
    for (project, file, content) in subsystem_sources {
        for (line, reference) in content {
            if !known.contains(&(project.clone(), name::fold(&name::nfc(&reference)))) {
                model.unparsed.push(UnparsedFile {
                    file: file.clone(),
                    line: Some(line),
                    reason: format!("subsystem membership references missing object {reference}"),
                });
            }
        }
    }
    model
        .subsystems
        .sort_by(|left, right| (&left.project, &left.path).cmp(&(&right.project, &right.path)));
    model.objects.sort_by(|left, right| {
        (&left.project, &left.kind, &left.name).cmp(&(&right.project, &right.kind, &right.name))
    });
    model.metadata_refs.sort();
    model.unparsed.sort();
    model.unparsed.dedup();
    model
}

fn excluded(root: &Path, path: &Path, excludes: &[Mask]) -> bool {
    path.ancestors()
        .take_while(|parent| *parent != root)
        .any(|parent| {
            let relative = fs::rel_path(root, parent);
            parent.file_name().is_some_and(|filename| {
                matches!(
                    filename.to_str(),
                    Some(".git" | "target" | "node_modules" | "bin")
                )
            }) || excludes.iter().any(|mask| mask.matches(&relative))
        })
}

// Recover the actual spelling of each path component even on case-sensitive filesystems.
fn resolve_path(context: &ObjectContext<'_>, base: &Path, components: &[&str]) -> PathBuf {
    components
        .iter()
        .fold(base.to_path_buf(), |directory, component| {
            if excluded(context.root, &directory, context.excludes) {
                return directory.join(component);
            }
            let mut cache = context.paths.borrow_mut();
            let entries = cache.entry(directory.clone()).or_insert_with(|| {
                let mut paths: Vec<_> = WalkDir::new(fs::extended(&directory))
                    .min_depth(1)
                    .max_depth(1)
                    .into_iter()
                    .filter_map(Result::ok)
                    .map(|entry| entry.into_path())
                    .collect();
                paths.sort();
                let mut entries = BTreeMap::new();
                for path in paths {
                    if let Some(filename) = path.file_name() {
                        entries
                            .entry(name::fold(&name::nfc(&filename.to_string_lossy())))
                            .or_insert(path);
                    }
                }
                entries
            });
            entries
                .get(&name::fold(&name::nfc(component)))
                .cloned()
                .unwrap_or_else(|| directory.join(component))
        })
}

fn walk_error(root: &Path, error: &walkdir::Error) -> UnparsedFile {
    UnparsedFile {
        file: error
            .path()
            .map_or_else(String::new, |path| fs::rel_path(root, path)),
        line: None,
        reason: "could not read directory".into(),
    }
}

fn problem(root: &Path, path: &Path, reason: &str) -> UnparsedFile {
    UnparsedFile {
        file: fs::rel_path(root, path),
        line: None,
        reason: reason.into(),
    }
}

fn field<'a>(data: &'a Definition, key: &str) -> &'a str {
    data.fields.get(key).map_or("", String::as_str)
}

fn safe_name(value: &str) -> bool {
    !value.is_empty() && !matches!(value, "." | "..") && !value.contains(['/', '\\', ':'])
}

fn belonging(data: &Definition) -> Belonging {
    if field(data, "objectBelonging") == "Adopted" {
        Belonging::Adopted
    } else {
        Belonging::Own
    }
}

fn common(data: &Definition) -> Option<CommonModuleProps> {
    (data.kind == "CommonModule").then(|| CommonModuleProps {
        server: field(data, "server") == "true",
        client_managed: field(data, "clientManagedApplication") == "true",
        client_ordinary: field(data, "clientOrdinaryApplication") == "true",
        external_connection: field(data, "externalConnection") == "true",
        server_call: field(data, "serverCall") == "true",
        global: field(data, "global") == "true",
        privileged: field(data, "privileged") == "true",
        return_values_reuse: data
            .fields
            .get("returnValuesReuse")
            .cloned()
            .unwrap_or_else(|| "DontUse".into()),
    })
}

struct ObjectContext<'a> {
    root: &'a Path,
    project: &'a str,
    excludes: &'a [Mask],
    paths: RefCell<BTreeMap<PathBuf, BTreeMap<String, PathBuf>>>,
}

fn append_object(
    context: &ObjectContext<'_>,
    path: &Path,
    data: Definition,
    child: Option<(&str, &str)>,
    subsystem_path: Option<&str>,
    model: &mut ProjectModel,
) {
    let ObjectContext {
        root,
        project,
        excludes,
        ..
    } = *context;
    let object_name = field(&data, "name").to_string();
    let owner = if data.kind == "Configuration" {
        "Configuration".into()
    } else {
        format!("{}.{}", data.kind, object_name)
    };
    let directory = path.parent().unwrap_or(Path::new(""));
    let mut object = MdObject {
        project: project.into(),
        kind: data.kind.clone(),
        name: object_name.clone(),
        uuid: data.uuid.clone(),
        belonging: belonging(&data),
        common: common(&data),
        attributes: data.attributes.clone(),
        module_files: vec![],
    };
    if data.kind == "Subsystem" {
        if let Some((parents, _)) = subsystem_path.and_then(|path| path.rsplit_once('/')) {
            object.kind = format!("Subsystem.{}/Subsystem", parents.replace('/', "/Subsystem."));
        }
    }
    let candidates: Vec<(&str, ModuleKind, Option<String>)> = if let Some((_, tag)) = child {
        match tag {
            "forms" => vec![(
                "Module.bsl",
                ModuleKind::FormModule,
                Some(format!("Form.{object_name}")),
            )],
            "commands" => vec![(
                "CommandModule.bsl",
                ModuleKind::CommandModule,
                Some(format!("Command.{object_name}")),
            )],
            _ => vec![],
        }
    } else {
        match data.kind.as_str() {
            "Configuration" => [
                "ManagedApplicationModule",
                "OrdinaryApplicationModule",
                "SessionModule",
                "ExternalConnectionModule",
            ]
            .into_iter()
            .map(|part| {
                (
                    match part {
                        "ManagedApplicationModule" => "ManagedApplicationModule.bsl",
                        "OrdinaryApplicationModule" => "OrdinaryApplicationModule.bsl",
                        "SessionModule" => "SessionModule.bsl",
                        _ => "ExternalConnectionModule.bsl",
                    },
                    ModuleKind::ApplicationModule,
                    Some(part.into()),
                )
            })
            .collect(),
            "CommonModule" => vec![("Module.bsl", ModuleKind::CommonModule, None)],
            "CommonForm" => vec![("Module.bsl", ModuleKind::FormModule, None)],
            "CommonCommand" => vec![("CommandModule.bsl", ModuleKind::CommandModule, None)],
            "WebService" | "HTTPService" | "IntegrationService" => {
                vec![("Module.bsl", ModuleKind::Unknown, None)]
            }
            _ => vec![
                (
                    "ManagerModule.bsl",
                    ModuleKind::ManagerModule,
                    Some("ManagerModule".into()),
                ),
                (
                    "ObjectModule.bsl",
                    ModuleKind::ObjectModule,
                    Some("ObjectModule".into()),
                ),
                (
                    "RecordSetModule.bsl",
                    ModuleKind::RecordSetModule,
                    Some("RecordSetModule".into()),
                ),
                (
                    "ValueManagerModule.bsl",
                    ModuleKind::ValueManagerModule,
                    Some("ValueManagerModule".into()),
                ),
            ],
        }
    };
    for (filename, kind, part) in candidates {
        if child.is_none() && !module_allowed(&data.kind, &kind) {
            continue;
        }
        let file_path = resolve_path(context, directory, &[filename]);
        if !excluded(root, &file_path, excludes) && file_path.is_file() {
            let mut implicit_names = match kind {
                ModuleKind::ManagerModule => data.predefined_names.clone(),
                ModuleKind::ObjectModule | ModuleKind::RecordSetModule | ModuleKind::ValueManagerModule => {
                    let mut names = data.context_names.clone();
                    let suffix = if kind == ModuleKind::RecordSetModule {
                        "RecordSet"
                    } else if kind == ModuleKind::ValueManagerModule {
                        "ValueManager"
                    } else {
                        "Object"
                    };
                    names.extend(standard_names(&format!("{}{suffix}", data.kind)));
                    names
                }
                ModuleKind::FormModule => {
                    let mut names = standard_names("Form");
                    let form = resolve_path(context, directory, &["Form.form"]);
                    if !excluded(root, &form, excludes) && form.is_file() {
                        match xml::read(root, &form) {
                            Ok(form) => names.extend(form.context_names),
                            Err(error) => model.unparsed.push(error),
                        }
                    }
                    names
                }
                _ => vec![],
            };
            implicit_names.sort_by_key(|n| (name::fold(n), n.clone()));
            implicit_names.dedup_by(|a, b| name::eq(a, b));
            object.module_files.push(ModuleFile {
                key: ModuleKey::new(
                    project,
                    child.map_or(owner.as_str(), |(owner, _)| owner),
                    part.as_deref(),
                ),
                implicit_names,
                kind,
                part,
                path: fs::rel_path(root, &file_path),
            });
        }
    }
    for (line, handler) in &data.handlers {
        let parts: Vec<_> = handler.split('.').collect();
        if parts.len() == 3
            && parts[0] == "CommonModule"
            && parts[1..].iter().all(|part| valid_identifier(part))
        {
            model.metadata_refs.push(MetadataRef {
                object: owner.clone(),
                file: fs::rel_path(root, path),
                line: *line,
                handler: handler.clone(),
            });
        } else {
            model.unparsed.push(UnparsedFile {
                file: fs::rel_path(root, path),
                line: Some(*line),
                reason: "invalid method reference: expected CommonModule.Module.Method".into(),
            });
        }
    }
    object.attributes.sort();
    object.attributes.dedup();
    object
        .module_files
        .sort_by(|left, right| left.key.cmp(&right.key));
    model.objects.push(object);
    for (tag, mut nested) in data.children {
        let nested_name = field(&nested, "name").to_string();
        if !safe_name(&nested_name) {
            model
                .unparsed
                .push(problem(root, path, "invalid embedded object name"));
            continue;
        }
        if matches!(tag.as_str(), "forms" | "commands") {
            let kind = if tag == "forms" { "Form" } else { "Command" };
            nested.kind = format!("{owner}/{kind}");
            let child_path = resolve_path(
                context,
                directory,
                &[if tag == "forms" { "Forms" } else { "Commands" }, &nested_name],
            )
            .join("inline.mdo");
            if !excluded(root, &child_path, excludes) {
                append_object(context, &child_path, nested, Some((&owner, &tag)), None, model);
            }
        } else if let Some(kind) = xml::collection_kind(&tag) {
            nested.kind = kind.into();
            append_object(context, path, nested, None, None, model);
        }
    }
}

fn valid_identifier(value: &str) -> bool {
    name::is_identifier(value)
}

fn module_allowed(owner: &str, module: &ModuleKind) -> bool {
    match module {
        ModuleKind::ManagerModule => matches!(
            owner,
            "Catalog"
                | "Document"
                | "DataProcessor"
                | "Report"
                | "InformationRegister"
                | "AccumulationRegister"
                | "AccountingRegister"
                | "CalculationRegister"
                | "ChartOfAccounts"
                | "ChartOfCalculationTypes"
                | "ChartOfCharacteristicTypes"
                | "ExchangePlan"
                | "BusinessProcess"
                | "Task"
                | "Enum"
                | "DocumentJournal"
                | "Constant"
                | "Sequence"
                | "SettingsStorage"
        ),
        ModuleKind::ObjectModule => matches!(
            owner,
            "Catalog"
                | "Document"
                | "DataProcessor"
                | "Report"
                | "ChartOfAccounts"
                | "ChartOfCalculationTypes"
                | "ChartOfCharacteristicTypes"
                | "ExchangePlan"
                | "BusinessProcess"
                | "Task"
        ),
        ModuleKind::RecordSetModule => matches!(
            owner,
            "InformationRegister" | "AccumulationRegister" | "AccountingRegister" | "CalculationRegister"
        ),
        ModuleKind::ValueManagerModule => owner == "Constant",
        _ => true,
    }
}

fn standard_names(context: &str) -> Vec<String> {
    include_str!("data/object-context.txt")
        .lines()
        .filter_map(|line| line.split_once('|'))
        .filter(|(kind, _)| *kind == context)
        .flat_map(|(_, names)| names.split('|').map(str::to_owned))
        .collect()
}
