//! Base history hints for modules changed in the MR.
use super::{Findings, RuleInput};
use crate::input::HistoryModules;
use bsla_core::boundaries::{counted_word, short_list};
use bsla_core::{label::inline_code, *};
use std::collections::BTreeMap;

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let (Some(diff), Some((base, _)), Some(history)) = (input.diff, input.base, input.history) else {
        return;
    };
    let none = HistoryModules::default();
    let modules = input.history_changed_modules.unwrap_or(&none);
    // Only substantive edits get hints. Any text change counts when checking co-changed modules.
    let (changed, touched) = (&modules.substantive, &modules.touched);
    let forward = |key: &ModuleKey| {
        diff.modules_renamed
            .iter()
            .find(|r| &r.from == key)
            .map_or_else(|| key.clone(), |r| r.to.clone())
    };
    let histories: BTreeMap<_, _> = history.modules.iter().map(|m| (forward(&m.module), m)).collect();
    for key in changed {
        let Some(m) = histories.get(key) else { continue };
        if !input.head.modules.iter().any(|module| &module.key == key) {
            continue;
        }
        let Some(module) = base.modules.iter().find(|module| module.key == m.module) else {
            continue;
        };
        let label = inline_code(&out.labels.module(key));
        let commits_word = counted_word(m.commits as usize, ["change", "changes"]);
        let months_word = counted_word(input.settings.history.months as usize, ["month", "months"]);
        let tasks_word = counted_word(m.tasks as usize, ["task", "tasks"]);
        let lines_word = counted_word(module.lines as usize, ["line", "lines"]);
        if m.hotspot {
            let pain = if m.pain {
                let callers = input
                    .base
                    .and_then(|(_, g)| g.modules.iter().find(|x| x.module == m.module))
                    .map_or(0, |x| x.ca_files);
                format!(
                    " {callers} {} {} on it, making it a pain zone too.",
                    counted_word(callers as usize, ["module", "modules"]),
                    counted_word(callers as usize, ["depends", "depend"])
                )
            } else {
                String::new()
            };
            out.push(Finding { rule: "hotspot".into(), module: Some(key.clone()), title: "you are editing a hotspot".into(), message: format!("You are editing hotspot {label}: {} {commits_word} in {} {months_word} across {} {tasks_word}, {} {lines_word} in base. Add tests.{pain}", m.commits, input.settings.history.months, m.tasks, module.lines), advice: Some("check test coverage of the changed logic.".into()), value: Some(m.commits.into()), threshold: Some(input.settings.history.hotspot_min_commits.into()), ..Default::default() });
        } else if m.pain {
            let callers = input
                .base
                .and_then(|(_, g)| g.modules.iter().find(|x| x.module == m.module))
                .map_or(0, |x| x.ca_files);
            out.push(Finding { rule: "pain-zone".into(), module: Some(key.clone()), title: "you are editing a pain zone module".into(), message: format!("Module {label}: {callers} {} {} on it, {} {commits_word} in {} {months_word} across {} {tasks_word}. Check callers and tests.", counted_word(callers as usize, ["module", "modules"]), counted_word(callers as usize, ["depends", "depend"]), m.commits, input.settings.history.months, m.tasks), advice: Some("check the impact on caller modules.".into()), value: Some(callers.into()), threshold: Some(input.settings.history.pain_min_callers.into()), ..Default::default() });
        }
        let partners: Vec<_> = history
            .pairs
            .iter()
            .filter_map(|p| {
                if p.same_family && !input.settings.history.coupling_same_family {
                    return None;
                }
                let other = if forward(&p.a) == *key {
                    &p.b
                } else if forward(&p.b) == *key {
                    &p.a
                } else {
                    return None;
                };
                let current = forward(other);
                // Treat target rewrites and deletions as changes.
                // Never suggest restoring a missing module.
                if touched.contains(&current)
                    || diff.modules_removed.contains(other)
                    || !input.head.modules.iter().any(|m| m.key == current)
                    || !base.modules.iter().any(|m| m.key == *other)
                {
                    return None;
                }
                Some(format!(
                    "{} ({} of {})",
                    inline_code(&out.labels.module(&current)),
                    p.shared,
                    m.commits
                ))
            })
            .enumerate()
            .map(|(i, mut partner)| {
                if i == 0 {
                    if let Some(end) = partner.rfind(')') {
                        partner.insert_str(
                            end,
                            &format!(" {}", counted_word(m.commits as usize, ["change", "changes"])),
                        );
                    }
                }
                partner
            })
            .collect();
        if !partners.is_empty() {
            out.push(Finding {
                rule: "change-coupling".into(),
                module: Some(key.clone()),
                title: "check related changes".into(),
                message: format!("This MR changes module {label} but omits its usual co-changed modules: {}. Did you miss a related change?", short_list(&partners, 3)),
                advice: Some("check whether related modules need changes.".into()),
                ..Default::default()
            });
        }
    }
}

#[cfg(test)]
mod tests;
