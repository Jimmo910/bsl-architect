use super::*;

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    if let (Some(diff), Some((_base, _))) = (input.diff, input.base) {
        if out.enabled("dynamic-call") {
            for call in &diff.unresolved_added {
                let kind = match call.kind {
                    UnresolvedKind::CommonModuleAccessor => "module lookup by name",
                    UnresolvedKind::Eval => "Eval",
                    UnresolvedKind::Execute => "Execute",
                };
                let mut item = finding(
                    "dynamic-call",
                    Some(call.module.clone()),
                    format!(
                        "Module {}, line {}: new dynamic call - {kind}{}{}.",
                        inline_code(&out.labels.module(&call.module)),
                        call.line,
                        call.accessor
                            .as_ref()
                            .map(|s| format!(", {}", inline_code(&out.labels.external_module(s))))
                            .unwrap_or_default(),
                        call.literal_module
                            .as_ref()
                            .map(|s| format!(", module {}", inline_code(&out.labels.external_module(s))))
                            .unwrap_or_default()
                    ),
                );
                item.sites.push(SiteRef {
                    file: call.file.clone(),
                    line: call.line,
                });
                out.push(item);
            }
        }
    }
    unparsed_files(input, out);
    if out.enabled("source-discrepancy") {
        let mut files: BTreeMap<&str, Vec<&Discrepancy>> = BTreeMap::new();
        for discrepancy in &input.head.discrepancies {
            if discrepancy.explained.is_none() {
                files.entry(&discrepancy.file).or_default().push(discrepancy);
            }
        }
        for (file, differences) in files {
            let module = input
                .head
                .modules
                .iter()
                .find(|m| m.path == file)
                .map(|m| m.key.clone());
            let mut item = finding(
                "source-discrepancy",
                module,
                format!(
                    "File {}: unexplained discrepancies between sources: {}.",
                    inline_code(file),
                    differences.len()
                ),
            );
            item.sites = differences
                .iter()
                .map(|d| SiteRef {
                    file: file.into(),
                    line: d.line,
                })
                .collect();
            out.push(item);
        }
    }
    if let Some(diff) = input.diff {
        out.check(
            input,
            "modules",
            "No new or removed modules.",
            &[],
            diff.modules_added.is_empty()
                && diff.modules_removed.is_empty()
                && diff.modules_renamed.is_empty()
                && diff.modules_split.is_empty(),
        );
    }
    out.check(
        input,
        "parse",
        "All files parsed. No unexplained discrepancies between sources.",
        &["unparsed-file", "source-discrepancy"],
        !std::iter::once(input.head)
            .chain(input.base.map(|(base, _)| base))
            .flat_map(|snapshot| &snapshot.discrepancies)
            .any(|d| d.explained.is_none()),
    );
}

/// In diff mode, report a parse failure only if absent from the base failure list.
fn unparsed_files(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    if !out.enabled("unparsed-file") {
        return;
    }
    let base_unparsed = input.base.map(|(base, _)| &base.unparsed);
    for file in input
        .head
        .unparsed
        .iter()
        .filter(|file| !base_unparsed.is_some_and(|known| known.iter().any(|old| old.file == file.file)))
    {
        let module = input
            .head
            .modules
            .iter()
            .find(|m| m.path == file.file)
            .map(|m| m.key.clone());
        let mut item = finding(
            "unparsed-file",
            module,
            format!(
                "Could not parse file {}{}: {}.",
                inline_code(&file.file),
                file.line
                    .map_or_else(String::new, |line| format!(", line {line}")),
                file.reason
            ),
        );
        if let Some(line) = file.line {
            item.sites.push(SiteRef {
                file: file.file.clone(),
                line,
            });
        }
        out.push(item);
    }
}
