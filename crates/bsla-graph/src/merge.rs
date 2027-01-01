use bsla_core::{name, *};
use std::collections::{BTreeMap, BTreeSet};

/// Known source discrepancies with IDs and descriptions for the report and README.
pub const KNOWN_DIFFERENCES: &[(&str, &str)] = &[
    ("local-name", "The receiver is a local name or module variable."),
    ("deleted-block", "The reference is in a deletion block."),
    (
        "dynamic-accessor",
        "The reference uses a dynamically resolved module.",
    ),
    (
        "global-unqualified",
        "Unqualified call to a global common module.",
    ),
    ("this-object", "Internal call via ThisObject."),
    (
        "non-export-target",
        "Call to a non-exported method of another module.",
    ),
    (
        "object-form-module",
        "The target is an object, form or command module.",
    ),
    (
        "test-collision",
        "A test references a module excluded from queries because project objects collide.",
    ),
    ("unparsed-file", "Discrepancy in a file with a parse error."),
];

/// Render known discrepancies as a Markdown table.
pub fn known_differences_markdown() -> String {
    let mut text = String::from("| ID | Description |\n|---|---|\n");
    for (id, description) in KNOWN_DIFFERENCES {
        text.push_str(&format!("| `{id}` | {description} |\n"));
    }
    text
}

fn discrepancy(
    kind: DiscrepancyKind,
    location: &Location,
    module: &ModuleKey,
    method: &str,
    explained: Option<&str>,
) -> Discrepancy {
    Discrepancy {
        detail: explained
            .and_then(|id| KNOWN_DIFFERENCES.iter().find(|entry| entry.0 == id))
            .map_or_else(|| "Analysis sources disagree.".into(), |entry| entry.1.into()),
        kind,
        file: location.file.clone(),
        line: location.line,
        col: location.col,
        target_module: Some(module.0.clone()),
        target_method: Some(method.into()),
        explained: explained.map(String::from),
    }
}

fn own_explanation(
    edge: &Edge,
    target: &Module,
    modules: &BTreeMap<&ModuleKey, &Module>,
    collisions: &BTreeSet<String>,
) -> Option<&'static str> {
    if collisions.contains(&target.key.0)
        && edge
            .from_module
            .as_ref()
            .and_then(|key| modules.get(key))
            .is_some_and(|module| module.role == ProjectRole::Test)
    {
        Some("test-collision")
    } else if edge.form == CallForm::GlobalUnqualified {
        Some("global-unqualified")
    } else if edge.form == CallForm::Internal && (edge.line, edge.col) != (edge.method_line, edge.method_col)
    {
        Some("this-object")
    } else if matches!(
        target.kind,
        ModuleKind::ObjectModule | ModuleKind::FormModule | ModuleKind::CommandModule
    ) {
        Some("object-form-module")
    } else if edge.from_module.as_ref() != Some(&target.key)
        && matches!(&edge.to, Target::Internal { method, .. }
            if target.methods.iter().any(|item| name::eq(&item.name, method))
                && !target.methods.iter().any(|item| name::eq(&item.name, method) && item.export))
    {
        Some("non-export-target")
    } else {
        None
    }
}

/// Merge sources by token range and target, then normalize the snapshot.
pub fn merge(
    mut own: OwnExtraction,
    lsp: &LspIndex,
    projects: Vec<Project>,
    revision: Revision,
    collisions: &BTreeSet<String>,
) -> Snapshot {
    own.normalize();
    let modules: BTreeMap<_, _> = own.modules.iter().map(|module| (&module.key, module)).collect();
    let files: BTreeMap<_, _> = own
        .modules
        .iter()
        .map(|module| (module.path.as_str(), module))
        .collect();
    // Multiple LSP positions in one token confirm a single reference site.
    let mut matched = BTreeSet::new();
    let mut positions: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (index, edge) in own.edges.iter().enumerate() {
        if matches!(edge.kind, EdgeKind::Call | EdgeKind::ByName) {
            if let Target::Internal { module, method } = &edge.to {
                positions
                    .entry((
                        edge.file.clone(),
                        edge.method_line,
                        module.clone(),
                        name::fold(method),
                    ))
                    .or_default()
                    .push(index);
            }
        }
    }
    let mut discrepancies = Vec::new();
    let mut added: Vec<Edge> = Vec::new();
    let mut seen_literals = BTreeSet::new();
    let unparsed_files: BTreeSet<_> = own.unparsed.iter().map(|item| item.file.as_str()).collect();
    let mut literals: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for site in &own.literal_sites {
        literals
            .entry((site.file.as_str(), site.line))
            .or_default()
            .push(site);
    }
    let mut rejections: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for site in &own.rejected {
        rejections
            .entry((site.file.as_str(), site.method_line, name::fold(&site.method)))
            .or_default()
            .push(site);
    }
    let mut seen = BTreeSet::new();
    for (key, locations) in &lsp.references {
        let Some((module_key, method_name)) = key.rsplit_once('#') else {
            continue;
        };
        let module_key = ModuleKey(module_key.into());
        let method = modules
            .get(&module_key)
            .and_then(|module| {
                module
                    .methods
                    .iter()
                    .find(|item| name::eq(&item.name, method_name))
            })
            .map_or(method_name, |method| method.name.as_str());
        let locations: BTreeSet<_> = locations.iter().collect();
        for location in locations {
            if !seen.insert((module_key.clone(), name::fold(method), location)) {
                continue;
            }
            let Some(caller) = files.get(location.file.as_str()) else {
                // LSP also indexes files outside the model. Report known parse errors and skip other unrelated
                // files.
                if unparsed_files.contains(location.file.as_str()) {
                    discrepancies.push(discrepancy(
                        DiscrepancyKind::LspOnly,
                        location,
                        &module_key,
                        method,
                        Some("unparsed-file"),
                    ));
                }
                continue;
            };
            let indices = positions.get(&(
                location.file.clone(),
                location.line,
                module_key.clone(),
                name::fold(method),
            ));
            let found = indices.and_then(|indices| {
                indices.iter().find(|&&index| {
                    let edge = &own.edges[index];
                    location.col < location.end_col
                        && edge.method_col < edge.method_end_col
                        && location.col < edge.method_end_col
                        && edge.method_col < location.end_col
                })
            });
            if let Some(&index) = found {
                matched.insert(index);
                continue;
            }
            let literal_site = literals
                .get(&(location.file.as_str(), location.line))
                .and_then(|sites| {
                    sites
                        .iter()
                        .copied()
                        .find(|site| (site.col..site.end_col).contains(&location.col))
                });
            let literal = literal_site.filter(|site| {
                caller.key == module_key && name::eq(&site.text, method)
                    || modules
                        .get(&module_key)
                        .is_some_and(|target| name::eq(&site.text, &format!("{}.{method}", target.name)))
            });
            let rejected = rejections
                .get(&(location.file.as_str(), location.line, name::fold(method)))
                .and_then(|sites| {
                    sites.iter().copied().find(|site| {
                        (site.method_col
                            ..site
                                .method_col
                                .saturating_add(site.method.encode_utf16().count() as u32))
                            .contains(&location.col)
                    })
                })
                .filter(|_| literal_site.is_none());
            if literal.is_none() {
                let explained = rejected.map(|site| match site.reason {
                    RejectReason::LocalName | RejectReason::ModuleVar => "local-name",
                    RejectReason::DeletedBlock => "deleted-block",
                    RejectReason::DynamicAccessor => "dynamic-accessor",
                });
                discrepancies.push(discrepancy(
                    DiscrepancyKind::LspOnly,
                    location,
                    &module_key,
                    method,
                    explained,
                ));
                if rejected.is_some() {
                    continue;
                }
            }
            if let Some(site) = literal {
                let key = (
                    site.file.clone(),
                    site.line,
                    site.col,
                    site.end_col,
                    module_key.clone(),
                    name::fold(method),
                );
                if !seen_literals.insert(key) {
                    continue;
                }
            }
            added.push(Edge {
                kind: if literal.is_some() {
                    EdgeKind::ByName
                } else {
                    EdgeKind::Call
                },
                form: if literal.is_some() {
                    CallForm::NameLiteral
                } else {
                    CallForm::Unrecognized
                },
                source: EdgeSource::Lsp,
                from_module: Some(caller.key.clone()),
                from_method: caller
                    .methods
                    .iter()
                    .find(|method| (method.line_start..=method.line_end).contains(&location.line))
                    .map(|method| method.name.clone()),
                from_object: None,
                to: Target::Internal {
                    module: module_key.clone(),
                    method: method.into(),
                },
                file: location.file.clone(),
                line: location.line,
                col: literal.map_or(location.col, |site| site.col),
                method_line: location.line,
                method_col: literal.map_or(location.col, |site| site.col),
                method_end_col: literal.map_or(location.end_col, |site| site.end_col),
            });
        }
    }
    for (index, edge) in own.edges.iter_mut().enumerate() {
        if matched.contains(&index) {
            edge.source = EdgeSource::Both;
            continue;
        }
        edge.source = EdgeSource::Own;
        if !matches!(edge.kind, EdgeKind::Call | EdgeKind::ByName) {
            continue;
        }
        if let Target::Internal { module, method } = &edge.to {
            let explained = modules
                .get(module)
                .and_then(|target| own_explanation(edge, target, &modules, collisions));
            if edge.kind == EdgeKind::ByName && explained != Some("test-collision") {
                continue;
            }
            discrepancies.push(discrepancy(
                DiscrepancyKind::OwnOnly,
                &Location {
                    file: edge.file.clone(),
                    line: edge.method_line,
                    col: edge.method_col,
                    end_col: edge.method_end_col,
                },
                module,
                method,
                explained,
            ));
        }
    }
    for module in &own.modules {
        let Some(symbols) = lsp.symbols.get(&module.key.0) else {
            continue;
        };
        let own_symbols: BTreeMap<_, _> = module
            .methods
            .iter()
            .map(|method| (name::fold(&method.name), method))
            .collect();
        let lsp_symbols: BTreeMap<_, _> = symbols
            .iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|symbol| (name::fold(symbol), symbol))
            .collect();
        for (folded, method) in &own_symbols {
            if !lsp_symbols.contains_key(folded) {
                discrepancies.push(discrepancy(
                    DiscrepancyKind::SymbolOwnOnly,
                    &Location {
                        file: module.path.clone(),
                        line: method.name_line,
                        col: method.name_col,
                        end_col: method.name_col,
                    },
                    &module.key,
                    &method.name,
                    None,
                ));
            }
        }
        for (folded, symbol) in &lsp_symbols {
            if !own_symbols.contains_key(folded) {
                discrepancies.push(discrepancy(
                    DiscrepancyKind::SymbolLspOnly,
                    &Location {
                        file: module.path.clone(),
                        line: 1,
                        col: 0,
                        end_col: 0,
                    },
                    &module.key,
                    symbol,
                    None,
                ));
            }
        }
    }
    // The existing parse finding covers all discrepancies in a malformed file.
    for item in &mut discrepancies {
        if unparsed_files.contains(item.file.as_str()) {
            item.explained = Some("unparsed-file".into());
            item.detail = "Discrepancy in a file with a parse error.".into();
        }
    }
    own.edges.extend(added);
    let mut snapshot = Snapshot {
        object_belongings: Default::default(),
        subsystems: vec![],
        revision,
        projects,
        modules: own.modules,
        edges: own.edges,
        unresolved: own.unresolved,
        unparsed: own.unparsed,
        discrepancies,
        unclassified_receivers: own.unclassified_receivers,
    };
    snapshot.normalize();
    snapshot
}
