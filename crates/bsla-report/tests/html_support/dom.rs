//! Browser scenarios use Node.js and jsdom installed separately from the product.
//!
//! Missing tools fail CI and skip local tests. BSLA_HTML_DOM_SKIP skips all Node.js checks even in CI.
//! BSLA_HTML_SKIP_LOG records each skipped test, including checks that do not use jsdom.
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;

/// Node.js executable.
const NODE: &str = "BSLA_HTML_NODE";
/// Path to jsdom.
const JSDOM: &str = "BSLA_HTML_JSDOM";
/// Path to the marked ES module.
const MARKED: &str = "BSLA_GFM_MARKED";
/// BSL Language Server for architecture checks.
const BSL_LS: &str = "BSL_LS_JAR";
/// A nonempty value identifies CI.
const PIPELINE: &str = "CI";
/// A nonempty value skips Node.js checks even in CI.
const SKIP: &str = "BSLA_HTML_DOM_SKIP";
/// Optional log of skipped test names.
const SKIP_LOG: &str = "BSLA_HTML_SKIP_LOG";

/// List Node.js and the tools required by this check.
fn needed_tools(needs: &[&str]) -> String {
    let mut names = vec!["Node.js".to_owned()];
    names.extend(needs.iter().map(|need| match *need {
        JSDOM => "jsdom".to_owned(),
        MARKED => "marked".to_owned(),
        BSL_LS => "BSL Language Server (BSL_LS_JAR)".to_owned(),
        other => other.to_owned(),
    }));
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.join(""),
    }
}

/// Describe the check based on its dependencies.
fn subject(needs: &[&str]) -> &'static str {
    if needs.contains(&MARKED) {
        "comment markup check with marked"
    } else if needs.contains(&JSDOM) {
        "map scenario in the browser model"
    } else {
        "non-map check"
    }
}

/// Explain the scope of BSLA_HTML_DOM_SKIP and list the tools this check needs.
pub fn skip_reason(needs: &[&str]) -> String {
    let (what, tools) = (subject(needs), needed_tools(needs));
    if needs.contains(&JSDOM) {
        format!(
            "{SKIP} is set: skipping {what} (requires {tools}) because the profile disables Node.js checks"
        )
    } else {
        format!(
            "{SKIP} is set: skipping {what} (requires {tools}) because the profile disables all Node.js checks, even those without jsdom"
        )
    }
}

/// Find missing or empty variables for Node.js and the requested tools.
fn missing_variables<'a>(get: &impl Fn(&str) -> Option<OsString>, needs: &[&'a str]) -> Vec<&'a str> {
    std::iter::once(NODE)
        .chain(needs.iter().copied())
        .filter(|name| get(name).is_none_or(|value| value.is_empty()))
        .collect()
}

/// Return the executable, None to skip or an error for missing CI dependencies.
/// Inject the reader so tests need no changes to the process environment.
pub fn resolve_needing(
    get: impl Fn(&str) -> Option<OsString>,
    needs: &[&str],
) -> Result<Option<OsString>, String> {
    let present = |name: &str| get(name).filter(|value| !value.is_empty());
    if present(SKIP).is_some() {
        return Ok(None);
    }
    let missing = missing_variables(&get, needs);
    if missing.is_empty() {
        return Ok(present(NODE));
    }
    if present(PIPELINE).is_none() {
        return Ok(None);
    }
    Err(format!(
        "in CI ({PIPELINE} is set), missing {}: cannot silently skip {}. For setup, see .github/workflows/ci.yml or explicitly set {SKIP}",
        missing.join(" and "),
        subject(needs)
    ))
}

/// Append the test name to the skip log.
pub fn record_skip(log: &Path, test: &str) {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .unwrap();
    // Write once per entry because multiple test binaries share the log.
    file.write_all(format!("{test}\n").as_bytes()).unwrap();
}

/// Print the reason and record the skip if logging is enabled.
pub fn skip(test: &str, reason: &str) {
    eprintln!("Skipping {test}: {reason}");
    if let Some(log) = std::env::var_os(SKIP_LOG) {
        record_skip(Path::new(&log), test);
    }
}

/// Return the Node.js path for a map scenario requiring jsdom.
pub fn node_with_jsdom(test: &str) -> Option<OsString> {
    node_needing(test, &[JSDOM])
}

/// Resolve Node.js and required tools. Log skips and fail on missing CI dependencies.
// A panic reports a setup error through a helper that returns an optional path.
#[allow(clippy::panic)]
pub fn node_needing(test: &str, needs: &[&str]) -> Option<OsString> {
    match resolve_needing(|name| std::env::var_os(name), needs) {
        Ok(Some(node)) => Some(node),
        Ok(None) => {
            if std::env::var_os(SKIP).is_some_and(|value| !value.is_empty()) {
                skip(test, &skip_reason(needs));
            } else {
                let missing = missing_variables(&|name| std::env::var_os(name), needs);
                skip(test, &format!("missing {}", missing.join(" and ")));
            }
            None
        }
        Err(reason) => panic!("{test}: {reason}"),
    }
}

/// Comment markup checks require Node.js, jsdom and marked.
// Only one of the test binaries that include this helper needs marked.
#[allow(dead_code)]
pub fn node_with_jsdom_and_marked(test: &str) -> Option<OsString> {
    node_needing(test, &[JSDOM, MARKED])
}
