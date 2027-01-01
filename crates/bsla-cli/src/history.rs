//! History is optional. Failure leaves the main analysis and exit code unchanged.
use bsla_core::{DiffResult, HistoryInfo, HistorySettings, ModuleKey, ModuleKind, Snapshot, fs, name};
use bsla_history::{BoundCommit, History, ReadMode};
use bsla_rules::HistoryModules;
use std::collections::BTreeMap;
use std::path::Path;

/// Keep the raw index in memory for subsequent processing.
#[derive(Debug)]
pub struct HistoryData {
    pub raw: Option<History>,
    pub bound: Vec<BoundCommit>,
    pub info: Option<HistoryInfo>,
    pub note: Option<String>,
    pub read_mode: Option<ReadMode>,
}

/// Use the base snapshot for diff and the head snapshot for analyze and query.
pub fn collect(
    root: &Path,
    snapshot: &Snapshot,
    settings: &HistorySettings,
    disabled: bool,
    base_dir: bool,
    cache: Option<&Path>,
) -> HistoryData {
    let reason = if disabled {
        Some("History disabled by --no-history")
    } else if !settings.enabled {
        Some("History disabled by history.enabled = false")
    } else if base_dir {
        Some("History unavailable when comparing directories (--base-dir)")
    } else if snapshot.revision.sha.is_none() {
        Some("History unavailable: revision has no SHA (git missing or outside a repository)")
    } else {
        None
    };
    let result = match (reason, snapshot.revision.sha.as_deref()) {
        (Some(reason), _) => Err(reason.to_owned()),
        (None, Some(sha)) => {
            bsla_history::read(root, sha, settings.months, cache).map_err(|error| error.to_string())
        }
        (None, None) => Err("History unavailable: revision has no SHA".into()),
    };
    match result {
        Ok(result) => {
            let bound = bsla_history::bind(&result.history, snapshot);
            HistoryData {
                info: Some(bsla_history::metrics_bound(
                    &result.history,
                    snapshot,
                    settings,
                    &bound,
                )),
                bound,
                raw: Some(result.history),
                note: None,
                read_mode: Some(result.mode),
            }
        }
        Err(reason) => HistoryData {
            raw: None,
            bound: Vec::new(),
            info: None,
            note: Some(reason),
            read_mode: None,
        },
    }
}

/// How the module source changed between base and head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Unchanged,
    /// Only call targets changed.
    RetargetOnly,
    Edited,
}

/// MR files for history analysis, including initialization edits that method hashes miss.
///
/// Use module renames from the diff without matching methods again. `touched` includes all source changes.
/// `substantive` excludes changes limited to call targets.
pub fn changed_modules(
    root: &Path,
    base_root: &Path,
    head: &Snapshot,
    base: &Snapshot,
    diff: &DiffResult,
) -> HistoryModules {
    let previous: BTreeMap<_, _> = base.modules.iter().map(|m| (&m.key, m)).collect();
    let retargets = Retargets::new(diff, base, head);
    let mut modules = HistoryModules::default();
    for module in &head.modules {
        let key = diff
            .modules_renamed
            .iter()
            .find(|r| r.to == module.key)
            .map_or(&module.key, |r| &r.from);
        let change = previous.get(key).map_or(Change::Edited, |old| {
            compare(&retargets, &root.join(&module.path), &base_root.join(&old.path))
        });
        if change != Change::Unchanged {
            modules.touched.insert(module.key.clone());
        }
        if change == Change::Edited {
            modules.substantive.insert(module.key.clone());
        }
    }
    modules
}

fn compare(retargets: &Retargets, head_path: &Path, base_path: &Path) -> Change {
    match (fs::read_text(head_path), fs::read_text(base_path)) {
        // Git exports blobs with LF. Checkout may convert LF to CRLF.
        (Ok(a), Ok(b)) => {
            let (head_text, base_text) = (normalized_text(&a), normalized_text(&b));
            if head_text == base_text {
                Change::Unchanged
            } else if head_text == retargets.apply(&base_text) {
                Change::RetargetOnly
            } else {
                Change::Edited
            }
        }
        // The parser recorded the error in unparsed. Compare raw bytes because invalid UTF-8 alone does not prove
        // an edit. Skip call target substitutions without decoded text.
        _ => match (
            std::fs::read(fs::extended(head_path)),
            std::fs::read(fs::extended(base_path)),
        ) {
            (Ok(a), Ok(b)) if normalized_bytes(&a).eq(normalized_bytes(&b)) => Change::Unchanged,
            _ => Change::Edited,
        },
    }
}

fn normalized_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Case-insensitive call target substitutions from the diff. Only common modules have call targets of the form
/// `Module.Method` in source.
#[derive(Debug, Default)]
struct Retargets {
    /// Base (module, method) to head target.
    methods: BTreeMap<(String, String), Target>,
    /// Base module to head module.
    modules: BTreeMap<String, String>,
}

/// Head target. Leave `module` or `method` empty for a case-insensitive match to keep the spelling at the call
/// site.
#[derive(Debug)]
struct Target {
    module: Option<String>,
    method: Option<String>,
}

/// Dot after a word and the bounds of the following name, skipping whitespace and line breaks.
#[derive(Clone, Copy)]
struct Dot {
    member_start: usize,
    member_end: Option<usize>,
}

impl Retargets {
    fn new(diff: &DiffResult, base: &Snapshot, head: &Snapshot) -> Self {
        let common = |snapshot: &'_ Snapshot| -> BTreeMap<ModuleKey, String> {
            snapshot
                .modules
                .iter()
                .filter(|m| m.kind == ModuleKind::CommonModule)
                .map(|m| (m.key.clone(), m.name.clone()))
                .collect()
        };
        let (base_common, head_common) = (common(base), common(head));
        let mut table = Self::default();
        for moved in &diff.methods_moved {
            if let (Some(from), Some(to)) = (base_common.get(&moved.from), head_common.get(&moved.to)) {
                // Keep the spelling at the call site unless the method changed under case-insensitive comparison.
                let renamed = name::fold(&moved.to_method) != name::fold(&moved.method);
                table.methods.insert(
                    (name::fold(from), name::fold(&moved.method)),
                    Target {
                        module: spelled_anew(from, to),
                        method: renamed.then(|| moved.to_method.clone()),
                    },
                );
            }
        }
        for renamed in &diff.methods_renamed {
            if let (Some(from), Some(to)) = (
                base_common.get(&renamed.base_module),
                head_common.get(&renamed.module),
            ) {
                table.methods.insert(
                    (name::fold(from), name::fold(&renamed.base_method)),
                    Target {
                        module: spelled_anew(from, to),
                        method: Some(renamed.method.clone()),
                    },
                );
            }
        }
        for renamed in &diff.modules_renamed {
            if let (Some(from), Some(to)) = (base_common.get(&renamed.from), head_common.get(&renamed.to)) {
                table.modules.insert(name::fold(from), to.clone());
            }
        }
        table
    }

    /// Rewrite base call targets to match the head. Match whole identifiers using `name::identifier_continue` at
    /// both ends. Preserve spaces and line breaks around the dot.
    fn apply(&self, text: &str) -> String {
        if self.methods.is_empty() && self.modules.is_empty() {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while at < chars.len() {
            if name::identifier_continue(chars[at]) {
                at = self.rewrite(&chars, at, &mut out);
            } else {
                out.push(chars[at]);
                at += 1;
            }
        }
        out
    }

    /// Write the word at `start`, substituting call targets as needed. Return the position after the word or the
    /// full `Module.Method` reference.
    fn rewrite(&self, chars: &[char], start: usize, out: &mut String) -> usize {
        let end = identifier_end(chars, start);
        let word: String = chars[start..end].iter().collect();
        let dot = dot_after(chars, end);
        if let Some(Dot {
            member_start,
            member_end: Some(stop),
        }) = dot
        {
            let member: String = chars[member_start..stop].iter().collect();
            if let Some(target) = self.methods.get(&(name::fold(&word), name::fold(&member))) {
                out.push_str(target.module.as_deref().unwrap_or(&word));
                out.extend(&chars[end..member_start]);
                out.push_str(target.method.as_deref().unwrap_or(&member));
                return stop;
            }
        }
        match dot.and_then(|_| self.modules.get(&name::fold(&word))) {
            Some(module) => out.push_str(module),
            None => out.push_str(&word),
        }
        end
    }
}

/// Use the head module name if it changed. Keep the call site's spelling for case-insensitive matches.
fn spelled_anew(from: &str, to: &str) -> Option<String> {
    (name::fold(from) != name::fold(to)).then(|| to.to_owned())
}

fn identifier_end(chars: &[char], start: usize) -> usize {
    chars[start..]
        .iter()
        .position(|c| !name::identifier_continue(*c))
        .map_or(chars.len(), |len| start + len)
}

fn skip_whitespace(chars: &[char], start: usize) -> usize {
    chars[start..]
        .iter()
        .position(|c| !c.is_whitespace())
        .map_or(chars.len(), |len| start + len)
}

/// Dot after the word ending at `end`, including surrounding spaces and line breaks.
fn dot_after(chars: &[char], end: usize) -> Option<Dot> {
    let dot = skip_whitespace(chars, end);
    (chars.get(dot) == Some(&'.')).then(|| {
        let member_start = skip_whitespace(chars, dot + 1);
        let member_end = chars
            .get(member_start)
            .is_some_and(|c| name::identifier_continue(*c))
            .then(|| identifier_end(chars, member_start));
        Dot {
            member_start,
            member_end,
        }
    })
}

// Preserve arbitrary bytes except for BOM and LF/CRLF/CR differences, as in read_text above.
fn normalized_bytes(bytes: &[u8]) -> impl Iterator<Item = u8> + '_ {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    bytes.iter().copied().enumerate().filter_map(move |(i, byte)| {
        if byte == b'\n' && i > 0 && bytes[i - 1] == b'\r' {
            None
        } else {
            Some(if byte == b'\r' { b'\n' } else { byte })
        }
    })
}

/// Compute the share with task numbers among included commits for the summary line.
pub fn summary(info: Option<&HistoryInfo>, note: Option<&str>) -> String {
    bsla_core::boundaries::history_status(info, note)
}

#[cfg(test)]
mod summary_tests {
    use super::*;

    #[test]
    fn stderr_history_uses_the_comment_words_and_integer_percentage() {
        let info = HistoryInfo {
            since: "2025-12-04".into(),
            until: "2026-12-04".into(),
            commits_total: 90,
            commits_used: 80,
            commits_with_task: 23,
            ..Default::default()
        };
        assert_eq!(
            summary(Some(&info), None),
            "History: 2025-12-04 to 2026-12-04. Commits: 90 total, 80 included, 23/80 with a task number (28.8%)."
        );
        assert_eq!(summary(None, Some("shallow clone")), "History: shallow clone.");
        // Use the same wording as the comment without repeating the heading.
        assert_eq!(
            summary(
                None,
                Some("History unavailable when comparing directories (--base-dir)")
            ),
            "History unavailable when comparing directories (--base-dir)."
        );
    }
}
