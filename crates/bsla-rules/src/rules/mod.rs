//! Register each family with a function taking RuleInput and Findings.
use crate::input::RuleInput;
use bsla_core::label::inline_code;
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};
macro_rules! families {
    ($($family:ident),* $(,)?) => {
        $(mod $family;)*
        pub(super) const FAMILIES: &[fn(&RuleInput<'_>, &mut Findings<'_>)] = &[$($family::evaluate),*];
    };
}
families![
    removed,    // Calls to removed targets.
    cycles,     // Cycles.
    coupling,   // Dependencies and size.
    exports,    // Exports.
    topics,     // Topics.
    parsing,    // Analysis coverage.
    boundaries, // Interface boundaries.
    compat,     // Compatibility and interceptors.
    signals,    // Combined module metrics.
    reference,  // Server calls and complexity growth.
    history,    // Change history.
    components, // Component graph and contracts.
    subsystems, // Subsystem quality and placement.
];
mod objects; // Shared object identity and owner renames.
mod violations; // Shared data for identifying new violations.
pub(super) fn finding(rule: &str, module: Option<ModuleKey>, message: String) -> Finding {
    let (title, advice) = match rule {
        "new-cycle" => (
            "new dependency cycle",
            "break the cycle by extracting shared logic or reversing calls.",
        ),
        "ce" => (
            "module depends on more modules",
            "check whether the new dependency is necessary.",
        ),
        "module-size" => ("module grew too large", "split the module by responsibility."),
        "topics" => (
            "module gained topics",
            "move methods for different topics into separate modules.",
        ),
        "unused-export" => (
            "new exported method with no calls",
            "remove Export or add the method to the public interface list.",
        ),
        "export-changed" => (
            "exported method with callers changed",
            "check compatibility with all callers.",
        ),
        "dynamic-call" => (
            "new call cannot be checked statically",
            "check the module and method names manually or replace the dynamic call with a direct call.",
        ),
        "unparsed-file" => (
            "could not parse file",
            "fix the parse error and rerun the analysis.",
        ),
        "source-discrepancy" => (
            "call detection sources disagree",
            "compare the listed code locations with the results from both sources.",
        ),
        _ => (
            "removed code still has callers",
            "restore the method or fix these calls.",
        ),
    };
    Finding {
        rule: rule.into(),
        level: Level::Info,
        module,
        title: title.into(),
        advice: Some(advice.into()),
        message,
        ..Default::default()
    }
}

pub(super) struct Findings<'a> {
    pub(super) settings: &'a Settings,
    pub(super) labels: bsla_core::label::LabelContext,
    pub(super) items: Vec<Finding>,
    pub(super) checks: Vec<Check>,
    /// Compute base violations in head names once per run on demand.
    pub(super) base_side_cell: std::cell::OnceCell<Option<std::rc::Rc<violations::BaseSide>>>,
}
impl Findings<'_> {
    /// Request only for head violations. Returns `None` without base or diff.
    pub(super) fn base_side(&self, input: &RuleInput<'_>) -> Option<std::rc::Rc<violations::BaseSide>> {
        self.base_side_cell
            .get_or_init(|| violations::compute(input, self.enabled("architecture")))
            .clone()
    }
    /// Add a passed check only for a full comparison with enabled, clean rules.
    fn check(&mut self, input: &RuleInput<'_>, id: &str, text: &str, rules: &[&str], additional: bool) {
        let (Some(_), Some((base, _))) = (input.diff, input.base) else {
            return;
        };
        if additional
            && input.head.unparsed.is_empty()
            && base.unparsed.is_empty()
            && rules
                .iter()
                .all(|rule| self.enabled(rule) && !self.items.iter().any(|f| f.rule == *rule))
        {
            self.checks.push(Check {
                id: id.into(),
                text: text.into(),
            });
        }
    }

    pub(super) fn enabled(&self, rule: &str) -> bool {
        matches!(
            self.settings.rules.get(rule),
            Some(RuleLevel::Info | RuleLevel::Warn | RuleLevel::Block)
        )
    }
    pub(super) fn push(&mut self, mut item: Finding) {
        item.level = match self.settings.rules.get(&item.rule) {
            Some(RuleLevel::Info) => Level::Info,
            Some(RuleLevel::Warn) => Level::Warn,
            Some(RuleLevel::Block) => Level::Block,
            _ => return,
        };
        item.message =
            bsla_core::boundaries::bounded_prose(&item.message, bsla_core::boundaries::FINDING_TEXT_LIMIT);
        item.advice = item
            .advice
            .map(|s| bsla_core::boundaries::bounded_prose(&s, bsla_core::boundaries::FINDING_TEXT_LIMIT));
        item.sites.sort();
        self.items.push(item);
    }
    pub(super) fn metric(
        &mut self,
        rule: &str,
        module: &ModuleKey,
        label: &str,
        value: u32,
        base: Option<u32>,
        threshold: u32,
    ) {
        if !self.enabled(rule) || threshold == 0 {
            return;
        }
        let violated = match base {
            // Cross the threshold or grow by at least one tenth of it.
            Some(previous) if rule == "module-size" => {
                value > threshold
                    && (previous <= threshold || value >= previous.saturating_add((threshold / 10).max(1)))
            }
            Some(previous) => value > previous,
            None => value > threshold,
        };
        if !violated {
            return;
        }
        let module_name = inline_code(&self.labels.module(module));
        let message = match (rule, base) {
            ("ce", Some(previous)) => {
                format!("{module_name} now depends on more modules. Outgoing coupling {previous} → {value}.")
            }
            ("ce", None) => format!(
                "{module_name} depends on {value} {}. Outgoing coupling exceeds the threshold of {threshold}.",
                bsla_core::boundaries::counted_word(value as usize, ["module", "modules"])
            ),
            ("module-size", Some(previous)) => {
                format!(
                    "{module_name} grew from {previous} to {value} {}, exceeding the threshold of {threshold}.",
                    bsla_core::boundaries::counted_word(value as usize, ["line", "lines"])
                )
            }
            ("module-size", None) => {
                format!(
                    "Module {module_name} has {value} {}, exceeding the threshold of {threshold}.",
                    bsla_core::boundaries::counted_word(value as usize, ["line", "lines"])
                )
            }
            (_, Some(previous)) => {
                format!("In module {module_name}, {label} increased from {previous} to {value}.")
            }
            (_, None) => {
                format!("Module {module_name}, {label}: {value}, above the threshold of {threshold}.")
            }
        };
        let mut item = finding(rule, Some(module.clone()), message);
        if base.is_none() {
            item.title = match rule {
                "ce" => "high Outgoing coupling",
                "module-size" => "module too large",
                "topics" => "module covers multiple topics",
                _ => &item.title,
            }
            .into();
        }
        item.value = Some(value.into());
        item.base_value = base.map(i64::from);
        item.threshold = Some(threshold.into());
        self.push(item);
    }
}

pub(super) fn previous_module<'a>(input: &'a RuleInput<'_>, key: &ModuleKey) -> Option<&'a Module> {
    let (snapshot, _) = input.base?;
    let previous = input
        .diff
        .and_then(|diff| diff.modules_renamed.iter().find(|r| &r.to == key))
        .map_or(key, |r| &r.from);
    snapshot.modules.iter().find(|m| &m.key == previous)
}

pub(super) fn ce_split_explanation(
    input: &RuleInput<'_>,
    previous: &ModuleMetrics,
    current: &ModuleMetrics,
    labels: &bsla_core::label::LabelContext,
) -> Option<String> {
    let diff = input.diff?;
    input.base?;
    let renamed = |key: &ModuleKey| {
        diff.modules_renamed
            .iter()
            .find(|r| &r.from == key)
            .map_or_else(|| key.clone(), |r| r.to.clone())
    };
    let before: BTreeSet<_> = previous.callees.iter().map(|c| renamed(&c.module)).collect();
    let after: BTreeSet<_> = current.callees.iter().map(|c| c.module.clone()).collect();
    let added: BTreeSet<_> = after.difference(&before).cloned().collect();
    let removed: BTreeSet<_> = before.difference(&after).cloned().collect();
    let mut explained = BTreeSet::new();
    let mut donors = BTreeSet::new();
    let mut parts = Vec::new();
    for split in &diff.modules_split {
        if !removed.contains(&renamed(&split.from)) {
            continue;
        }
        let targets: BTreeSet<_> = split
            .into
            .iter()
            .filter(|key| added.contains(*key))
            .cloned()
            .collect();
        if targets.len() < 2 || !explained.is_disjoint(&targets) {
            continue;
        }
        let donor = inline_code(&labels.module(&split.from));
        donors.insert(renamed(&split.from));
        explained.extend(targets.iter().cloned());
        let used = split.into.iter().filter(|key| after.contains(*key)).count();
        parts.push((donor, targets.len(), used));
    }
    if parts.is_empty() || removed != donors {
        return None;
    }
    let other: Vec<_> = added.difference(&explained).collect();
    let growth: usize = parts.iter().map(|(_, n, _)| n - 1).sum::<usize>() + other.len();
    if usize::try_from(current.ce.checked_sub(previous.ce)?).ok()? != growth {
        return None;
    }
    if let [(donor, _, count)] = parts.as_slice() {
        if other.is_empty() {
            let ending = bsla_core::boundaries::counted_word(*count, ["part", "parts"]);
            return Some(format!(
                "module {donor} split and the caller now uses {count} {ending}"
            ));
        }
    }
    let mut reasons: Vec<_> = parts
        .iter()
        .map(|(donor, n, _)| format!("+{} from splitting {donor}", n - 1))
        .collect();
    if !other.is_empty() {
        let mut names = other
            .iter()
            .map(|key| inline_code(&labels.module(key)))
            .collect::<Vec<_>>();
        names.sort_by_key(|s| name::fold(s));
        let names = bsla_core::boundaries::short_list(&names, 3);
        let count = other.len();
        let ending = bsla_core::boundaries::counted_word(count, ["new dependency", "new dependencies"]);
        reasons.push(format!("+{count} {ending} ({names})"));
    }
    Some(reasons.join(", "))
}

pub(super) fn previous_export(input: &RuleInput<'_>, key: &ModuleKey, method: &str) -> bool {
    let direct = previous_module(input, key).is_some_and(|module| {
        module
            .methods
            .iter()
            .any(|m| name::eq(&m.name, method) && m.export)
    });
    direct
        || input.diff.filter(|_| input.base.is_some()).is_some_and(|diff| {
            diff.methods_moved.iter().any(|moved| {
                &moved.to == key
                    && name::eq(&moved.to_method, method)
                    && input.base.is_some_and(|(base, _)| {
                        base.modules.iter().any(|module| {
                            module.key == moved.from
                                && module
                                    .methods
                                    .iter()
                                    .any(|m| m.export && name::eq(&m.name, &moved.method))
                        })
                    })
            })
        })
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum RemovedTarget {
    Known(ModuleKey),
    Unknown { project: String, receiver: String },
}

fn removed_target(base: &Snapshot, call: &RemovedCall) -> RemovedTarget {
    bsla_core::label::removed_call_target(base, call).map_or_else(
        || RemovedTarget::Unknown {
            project: call.from_module.project().into(),
            receiver: name::fold(&call.module),
        },
        RemovedTarget::Known,
    )
}

#[cfg(test)]
pub(crate) use self::subsystems::seed_subsystem_test_input;

#[cfg(test)]
#[path = "threshold_tests.rs"]
mod threshold_tests;
