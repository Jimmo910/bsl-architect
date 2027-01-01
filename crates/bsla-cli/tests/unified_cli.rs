#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use bsla_core::*;
use std::{path::Path, process::Command};

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn diff_serializes_local_rename_and_only_name_based_export_finding() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-unified-matching");
    let out = tempfile::tempdir().unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .args(["diff", "--no-history", "--no-cache", "--repo"])
        .arg(fixture.join("head"))
        .arg("--base-dir")
        .arg(fixture.join("base"))
        .arg("--out")
        .arg(out.path())
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report =
        bsla_report::parse_report(&fs::read_text(out.path().join("architecture.json")).unwrap()).unwrap();
    let diff = report.diff.unwrap();
    let key = ModuleKey::new("Рабочий", "CommonModule.Скрытый", None);
    assert_eq!(
        diff.methods_renamed,
        vec![MethodChange {
            base_module: key.clone(),
            base_method: "РассчитатьСумму".into(),
            base_line: 2,
            module: key.clone(),
            method: "РассчитатьСуммы".into(),
            line: 2,
        }]
    );
    assert_eq!(diff.methods_added, []);
    assert_eq!(diff.sites_added, []);
    assert_eq!(diff.sites_removed, []);
    assert_eq!(
        report
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.level.clone(), f.module.clone()))
            .collect::<Vec<_>>(),
        [("export-changed", Level::Info, Some(key))]
    );
}
