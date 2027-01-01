#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
#[path = "html_support/dom.rs"]
mod dom;
use bsla_core::*;
use bsla_report::*;
use common::*;
fn render(r: &Report) -> String {
    render_comment(
        r,
        &CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    )
}

#[test]
fn structural_rows_use_contract_order_and_all_metric_deltas() {
    let mut r = report(ReportMode::Diff);
    r.findings.clear();
    r.diff.as_mut().unwrap().metric_deltas = [
        ("Сосед", DeltaRelation::Neighbor),
        ("Удалён", DeltaRelation::Removed),
        ("Изменён", DeltaRelation::Changed),
        ("После", DeltaRelation::Renamed),
        ("Добавлен", DeltaRelation::Added),
    ]
    .map(|(n, relation)| MetricDelta {
        base_module: if relation == DeltaRelation::Added {
            None
        } else {
            Some(key(if relation == DeltaRelation::Renamed {
                "До"
            } else {
                n
            }))
        },
        head_module: if relation == DeltaRelation::Removed {
            None
        } else {
            Some(key(n))
        },
        base: if relation == DeltaRelation::Added {
            None
        } else {
            Some(metrics(n))
        },
        head: if relation == DeltaRelation::Removed {
            None
        } else {
            Some(metrics(n))
        },
        relation,
    })
    .into();
    let out = render(&r);
    let rows: Vec<_> = out.lines().filter(|l| l.starts_with("| `")).collect();
    assert_eq!(
        rows,
        vec![
            "| `Добавлен` | added | 5 | 🟡 5 | 3 / 4 | 0.63 | 1 |",
            "| `До` → `После` | renamed | 5 | 🟡 5 = | 3 / 4 | 0.63 | 1 = |",
            "| `Изменён` | changed | 5 | 🟡 5 = | 3 / 4 | 0.63 | 1 = |",
            "| `Удалён` | removed | 5 | 🟡 5 | 3 / 4 | 0.63 | 1 |",
            "| `Сосед` | affected | 5 | 🟡 5 = | 3 / 4 | 0.63 | 1 = |"
        ]
    );
    assert!(!out.contains("| Topic"));
}

#[test]
fn neutral_columns_and_colors_do_not_affect_verdict() {
    let mut r = report(ReportMode::Diff);
    r.findings.clear();
    let d = &mut r.diff.as_mut().unwrap().metric_deltas[0];
    d.head.as_mut().unwrap().lcom4 = 50;
    d.head.as_mut().unwrap().ce = 100;
    assert!(render(&r).starts_with("<!-- bsl-architect:report -->\n🟢 **No findings**"));
}

#[test]
fn escapes_untrusted_html_tables_and_code_fences() {
    let mut r = report(ReportMode::Diff);
    r.findings[0].message = "<script>text</script>\n# Heading `код`".into();
    r.settings.deviations.push(Deviation {
        key: "rules.`x_y`".into(),
        default: "a|b".into(),
        value: "<br>".into(),
    });
    let out = render(&r);
    assert!(out.contains("&lt;script&gt;text&lt;/script&gt; \\# Heading `код`"));
    assert!(out.contains("| <code>rules&#46;&#96;x&#95;y&#96;</code> | a&#124;b | &lt;br&gt; |"));
    assert!(!out.contains("<script>"));
}

#[test]
fn long_messages_keep_unicode_limit_and_balanced_details() {
    let mut r = report(ReportMode::Diff);
    let mut f = finding(Level::Block);
    f.title = "long finding".into();
    f.message = "module_name ".repeat(3000);
    f.advice = Some("check ".repeat(1000));
    r.findings = vec![f; 1000];
    let out = render_comment(
        &r,
        &CommentOptions {
            artifacts_url: None,
            max_chars: 4000,
        },
    );
    assert!(out.chars().count() <= 4000);
    assert_eq!(out.matches("**What to do:**").count(), 5);
    assert!(out.contains("and 995 more"));
    assert_eq!(
        out.matches("<details>").count(),
        out.matches("</details>").count()
    );
}

#[test]
fn links_preserve_query_and_escape_parentheses() {
    let r = report(ReportMode::Diff);
    let out = render_comment(
        &r,
        &CommentOptions {
            artifacts_url: Some("https://example.test/() /?ref=main#old".into()),
            max_chars: 60000,
        },
    );
    assert!(out.contains(
        "[Architecture map (HTML)](https://example.test/%28%29%20/architecture.html?ref=main#old)"
    ));
    assert!(out.contains("[Metrics guide](https://example.test/%28%29%20/architecture.html?ref=main#guide)"));
}

#[test]
fn limits_count_test_places_before_grouping_them() {
    let mut r = report(ReportMode::Diff);
    let mut test = module("Тесты");
    test.role = ProjectRole::Test;
    r.head.modules.push(test.clone());
    let mut f = finding(Level::Block);
    f.title = "calls remain".into();
    f.message = "Calls to the removed method remain:".into();
    f.advice = Some("fix the calls.".into());
    f.sites = (1..=15)
        .rev()
        .map(|line| SiteRef {
            file: test.path.clone(),
            line,
        })
        .collect();
    r.findings = vec![f];
    let out = render(&r);
    assert!(out.contains("- 🔴 tests `Тесты`, lines 1, 2, 3, 4, 5, 6, 7, 8, 9 and 10\n"));
    assert!(out.contains("and 5 more - see the full architecture map"));
    assert!(!out.contains("11, 12"));
}

#[test]
fn suppression_keeps_severity_and_other_methods_in_the_same_module() {
    let mut r = report(ReportMode::Diff);
    let mut removed = finding(Level::Warn);
    removed.rule = "removed-call".into();
    removed.message = "`Заплаты.Старый` was removed but is still called:".into();
    let mut export = finding(Level::Block);
    export.rule = "export-changed".into();
    export.title = "exported method with callers changed".into();
    export.message = "Exported method `Заплаты.Старый` was removed.".into();
    let mut other = export.clone();
    other.level = Level::Info;
    other.message = "Exported method `Заплаты.Другой` body changed.".into();
    r.findings = vec![removed, export, other];
    let diff = r.diff.as_mut().unwrap();
    diff.removed_calls = vec![RemovedCall {
        kind: RemovedKind::Method,
        module: "Заплаты".into(),
        method: "Старый".into(),
        file: r.findings[0].sites[0].file.clone(),
        line: r.findings[0].sites[0].line,
        from_module: key("Клиент"),
        from_method: None,
        ..Default::default()
    }];
    diff.exports_changed = vec![ExportChange {
        module: key("Заплаты"),
        method: "Старый".into(),
        change: ExportChangeKind::Removed,
        callers_base: r.findings[0].sites.clone(),
        callers_head: r.findings[0].sites.clone(),

        compatibility: Compatibility::Incompatible,
        ..Default::default()
    }];
    let out = render(&r);
    assert!(out.contains("🔴 **Merge blocked: module depends on more modules**"));
    assert!(!out.contains("Worth checking (non-blocking)"));
    assert!(!out.contains("Exported method `Заплаты.Старый`"));
    assert!(out.contains("Exported method `Заплаты.Другой`"));
    r.findings[0].message = bsla_core::name::fold(&r.findings[0].message);
    assert!(!render(&r).contains("Exported method `Заплаты.Старый`"));
}

#[test]
fn escaping_cannot_overflow_the_minimum_limit() {
    let mut r = report(ReportMode::Diff);
    let mut f = finding(Level::Block);
    f.title = "&".repeat(1000);
    f.message = "&".repeat(1000);
    f.advice = Some("&".repeat(1000));
    r.findings = vec![f; 1000];
    let out = render_comment(
        &r,
        &CommentOptions {
            artifacts_url: None,
            max_chars: 4000,
        },
    );
    assert!(out.chars().count() <= 4000);
    assert_eq!(out.matches("**What to do:**").count(), 20);
    assert!(out.contains("and 980 more"));
    assert!(out.contains("<summary>Details</summary>"));
}

#[test]
fn reduction_removes_table_then_info_then_extra_warnings_then_extra_blocks() {
    let mut r = report(ReportMode::Diff);
    let message = "Check the module call. ".repeat(20);
    r.findings = [Level::Block, Level::Warn, Level::Info]
        .into_iter()
        .flat_map(|level| {
            let message = &message;
            (0..25).map(move |i| {
                let mut f = finding(level.clone());
                f.message = format!("{i:02} {message}");
                f.title = "new finding".into();
                f.advice = Some("check the call.".into());
                f.sites.clear();
                f
            })
        })
        .collect();
    let full = render(&r);
    let size = full.chars().count();
    let section = |title: &str| {
        let start = full.find(&format!("<details><summary>{title}")).unwrap();
        let end = start + full[start..].find("</details>\n\n").unwrap() + "</details>\n\n".len();
        full[start..end].chars().count()
    };
    let table = section("Coupling and Cohesion of affected modules");
    let info = section("For information: 25");
    let render_limit = |max_chars| {
        render_comment(
            &r,
            &CommentOptions {
                artifacts_url: None,
                max_chars,
            },
        )
    };
    let without_table = render_limit(size - 1);
    assert!(!without_table.contains("<summary>Coupling"));
    assert!(without_table.contains("<summary>For information: 25"));
    assert_eq!(without_table.matches("- 🟡 ").count(), 20);
    let without_info = render_limit(size - table - 1);
    assert!(!without_info.contains("<summary>For information"));
    assert_eq!(without_info.matches("- 🟡 ").count(), 20);
    assert_eq!(without_info.matches("**What to do:**").count(), 20);
    let five_warnings = render_limit(size - table - info - 1);
    assert_eq!(five_warnings.matches("- 🟡 ").count(), 5);
    assert_eq!(five_warnings.matches("**What to do:**").count(), 20);
    let five_blocks = render_limit(five_warnings.chars().count() - 1);
    assert_eq!(five_blocks.matches("**What to do:**").count(), 5);
    assert!(five_blocks.contains("and 20 more - see the full architecture map"));
}

fn moved_report() -> Report {
    let mut r = report(ReportMode::Diff);
    let source = ModuleKey::new("Расширение", "Document.Заказ", Some("ManagerModule"));
    let destination = ModuleKey::new("Расширение", "Catalog.Товары", Some("ObjectModule"));
    r.base.as_mut().unwrap().modules = vec![Module {
        key: source.clone(),
        project: "Расширение".into(),
        owner: "Document.Заказ".into(),
        part: Some("ManagerModule".into()),
        kind: ModuleKind::ManagerModule,
        ..Default::default()
    }];
    r.head.modules = vec![Module {
        key: destination.clone(),
        project: "Расширение".into(),
        owner: "Catalog.Товары".into(),
        part: Some("ObjectModule".into()),
        kind: ModuleKind::ObjectModule,
        ..Default::default()
    }];
    let labels = bsla_core::label::LabelContext::new(&r.head, r.base.as_ref());
    r.diff.as_mut().unwrap().metric_deltas = vec![
        MetricDelta {
            relation: DeltaRelation::Removed,
            base_module: Some(source.clone()),
            head_module: None,
            base: Some(ModuleMetrics {
                module: source.clone(),
                ..Default::default()
            }),
            head: None,
        },
        MetricDelta {
            relation: DeltaRelation::Added,
            base_module: None,
            head_module: Some(destination.clone()),
            base: None,
            head: Some(ModuleMetrics {
                module: destination.clone(),
                ..Default::default()
            }),
        },
    ];
    r.diff.as_mut().unwrap().methods_moved = ["Получить", "Проверить"]
        .map(|method| MovedMethod {
            method: method.into(),
            from: source.clone(),
            to: destination.clone(),
            to_method: format!("{method}Данные"),
            basis: MoveBasis::NameAndBody,
            base_line: 1,
            line: 1,
        })
        .into();
    r.diff.as_mut().unwrap().exports_changed = ["Получить", "Проверить"]
        .map(|method| ExportChange {
            module: source.clone(),
            method: method.into(),
            change: ExportChangeKind::Moved,
            callers_base: vec![SiteRef {
                file: "Клиент.bsl".into(),
                line: 1,
            }],
            callers_head: vec![SiteRef {
                file: "Клиент.bsl".into(),
                line: 1,
            }],
            ..Default::default()
        })
        .into();
    r.findings = ["Получить", "Проверить"]
        .map(|method| Finding {
            rule: "export-changed".into(),
            level: Level::Info,
            module: Some(source.clone()),
            message: format!(
                "Exported method {}: moved. Call sites in base: 1, in head: 1.",
                bsla_core::label::inline_code(&labels.method(&source, method))
            ),
            ..Default::default()
        })
        .into();
    for (finding, change) in r
        .findings
        .iter_mut()
        .zip(&r.diff.as_ref().unwrap().exports_changed)
    {
        finding.message =
            bsla_core::export_text::message(&r.head, r.base.as_ref(), r.diff.as_ref(), change, &labels);
    }
    r
}

#[test]
fn coverage_moved_export_stays_one_info_item_per_finding_with_shared_html_labels() {
    let r = moved_report();
    let before = r.clone();
    let out = render(&r);
    assert!(out.contains("<summary>For information: 1</summary>"));
    assert!(out.contains("- In `Document.Заказ/Manager`, 2 exported methods (moved): `Получить`, `Проверить`. Call sites in base: 2 (tests: 0), in head: 2 (tests: 0).\n"));
    for label in ["Document.Заказ/Manager", "Catalog.Товары/Object"] {
        assert!(out.contains(&format!("| `{label}` |")));
    }
    assert!(!out.contains("ManagerModule"));
    assert_eq!(r, before);
}

fn hostile_report_with_name(name: &str) -> Report {
    let mut r = report(ReportMode::Diff);
    let k = key(name);
    let d = &mut r.diff.as_mut().unwrap().metric_deltas[0];
    d.head_module = Some(k.clone());
    d.base_module = Some(k.clone());
    r.head.modules = vec![module(name)];
    r.base.as_mut().unwrap().modules.clone_from(&r.head.modules);
    let labels = bsla_core::label::LabelContext::new(&r.head, r.base.as_ref());
    r.findings = vec![Finding {
        level: Level::Warn,
        message: format!(
            "Module {}: <script> & [text].",
            bsla_core::label::inline_code(&labels.module(&k))
        ),
        ..Default::default()
    }];
    r
}

fn hostile_report() -> Report {
    hostile_report_with_name("Имя_с|<тег>&`")
}

#[test]
fn coverage_escapes_user_module_labels_in_table_messages_and_service() {
    let r = hostile_report();
    let out = render(&r);
    assert!(out.contains("| <code>Имя&#95;с&#124;&lt;тег&gt;&amp;&#96;</code> | changed |"));
    assert!(out.contains(
        "- 🟡 Module <code>Имя&#95;с&#124;&lt;тег&gt;&amp;&#96;</code>: &lt;script&gt; &amp; \\[text\\]."
    ));
    assert!(!out.contains("<тег>"));
    assert!(!out.contains("<script>"));
}

#[test]
fn coverage_table_sorts_labels_without_case_inside_every_relation() {
    let mut r = report(ReportMode::Diff);
    r.findings.clear();
    let mut deltas = Vec::new();
    // Supply groups and labels in reverse order to check case-insensitive sorting.
    for (prefix, relation) in [
        ("Сосед", DeltaRelation::Neighbor),
        ("Удалён", DeltaRelation::Removed),
        ("Изменён", DeltaRelation::Changed),
        ("Переименован", DeltaRelation::Renamed),
        ("Добавлен", DeltaRelation::Added),
    ] {
        for suffix in ["Я", "ю", "А"] {
            let name = format!("{prefix}{suffix}");
            let base_name = if relation == DeltaRelation::Renamed {
                format!("До{suffix}")
            } else {
                name.clone()
            };
            let has_base = relation != DeltaRelation::Added;
            let has_head = relation != DeltaRelation::Removed;
            deltas.push(MetricDelta {
                relation: relation.clone(),
                base_module: has_base.then(|| key(&base_name)),
                head_module: has_head.then(|| key(&name)),
                base: has_base.then(|| metrics(&base_name)),
                head: has_head.then(|| metrics(&name)),
            });
        }
    }
    let manager = ModuleKey::new("Расширение", "Document.А", Some("ManagerModule"));
    for k in [key("Я"), manager.clone()] {
        let mut metric = metrics("Я");
        metric.module = k.clone();
        deltas.push(MetricDelta {
            relation: DeltaRelation::Changed,
            base_module: Some(k.clone()),
            head_module: Some(k),
            base: Some(metric.clone()),
            head: Some(metric),
        });
    }
    r.head.modules.push(Module {
        key: manager,
        project: "Расширение".into(),
        owner: "Document.А".into(),
        part: Some("ManagerModule".into()),
        kind: ModuleKind::ManagerModule,
        ..Default::default()
    });
    r.diff.as_mut().unwrap().metric_deltas = deltas;
    let out = render(&r);
    let rows: Vec<_> = out.lines().filter(|line| line.starts_with("| `")).collect();
    let mut expected = Vec::new();
    for (prefix, relation, structural) in [
        ("Добавлен", "added", true),
        ("Переименован", "renamed", false),
        ("Изменён", "changed", false),
        ("Удалён", "removed", true),
        ("Сосед", "affected", false),
    ] {
        for suffix in ["А", "ю", "Я"] {
            let label = if prefix == "Переименован" {
                format!("`До{suffix}` → `{prefix}{suffix}`")
            } else {
                format!("`{prefix}{suffix}`")
            };
            let equal = if structural { "" } else { " =" };
            expected.push(format!(
                "| {label} | {relation} | 5 | 🟡 5{equal} | 3 / 4 | 0.63 | 1{equal} |"
            ));
        }
    }
    expected.insert(
        6,
        "| `Document.А/Manager` | changed | 5 | 🟡 5 = | 3 / 4 | 0.63 | 1 = |".into(),
    );
    expected.insert(10, "| `Я` | changed | 5 | 🟡 5 = | 3 / 4 | 0.63 | 1 = |".into());
    assert_eq!(rows, expected);
    r.diff.as_mut().unwrap().metric_deltas.reverse();
    assert_eq!(render(&r), out);
}

// Use the same test dependencies as tests/html_behavior.rs.
fn check_dom(node: &std::ffi::OsStr, script: &str, input: &serde_json::Value) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new(node)
        .args(["-e", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(input).unwrap())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[ignore = "Requires BSLA_HTML_NODE and BSLA_HTML_JSDOM"]
fn coverage_moved_rows_match_shared_labels_for_every_basis_in_dom() {
    let Some(node) = dom::node_with_jsdom("coverage_moved_rows_match_shared_labels_for_every_basis_in_dom")
    else {
        return;
    };
    let r = moved_report();
    let original = render(&r);
    let pages: Vec<_> = [
        (MoveBasis::NameAndBody, "by name and body"),
        (MoveBasis::Name, "by name"),
        (MoveBasis::NearName, "by similar name"),
        (MoveBasis::Similarity, "by body similarity"),
        (MoveBasis::Callers, "by callers"),
    ]
    .into_iter()
    .map(|(basis, label)| {
        let mut variant = r.clone();
        for moved in &mut variant.diff.as_mut().unwrap().methods_moved {
            moved.basis = basis.clone();
        }
        assert_eq!(render(&variant), original);
        serde_json::json!({"html": render_html(&variant), "rows": [
            format!("Document.Заказ/Manager.Получить → Catalog.Товары/Object.ПолучитьДанные · {label}"),
            format!("Document.Заказ/Manager.Проверить → Catalog.Товары/Object.ПроверитьДанные · {label}"),
        ]})
    })
    .collect();
    check_dom(
        &node,
        r"
const assert = require('node:assert/strict');
const {JSDOM,VirtualConsole} = require(process.env.BSLA_HTML_JSDOM);
for (const page of JSON.parse(require('node:fs').readFileSync(0,'utf8'))) {
    const errors=[]; const vc=new VirtualConsole();vc.on('jsdomError',e=>errors.push(e.message));
    const dom=new JSDOM(page.html,{runScripts:'dangerously',virtualConsole:vc,pretendToBeVisual:true});
    const d=dom.window.document;
    const section=[...d.querySelectorAll('details')].find(n=>n.querySelector('summary')?.textContent.startsWith('Moved methods'));
    assert.ok(section);section.open=true;section.dispatchEvent(new dom.window.Event('toggle'));
    assert.deepEqual([...section.querySelectorAll('li')].map(n=>n.textContent),page.rows);
    assert.deepEqual(errors,[]);dom.window.close();
}
",
        &serde_json::json!(pages),
    );
}

#[test]
#[ignore = "Requires BSLA_HTML_NODE, BSLA_HTML_JSDOM and BSLA_GFM_MARKED"]
fn coverage_gfm_preserves_code_text_and_table_cells() {
    let test = "coverage_gfm_preserves_code_text_and_table_cells";
    // Without marked (BSLA_GFM_MARKED), fail in CI and report a skip locally.
    let Some(node) = dom::node_with_jsdom_and_marked(test) else {
        return;
    };
    check_dom(
        &node,
        r"
(async()=>{
const assert=require('node:assert/strict');
const {marked}=await import(require('node:url').pathToFileURL(process.env.BSLA_GFM_MARKED));
const {JSDOM}=require(process.env.BSLA_HTML_JSDOM);
const cases=JSON.parse(require('node:fs').readFileSync(0,'utf8'));
for (const {markdown,name} of cases) {
const dom=new JSDOM(marked.parse(markdown,{gfm:true})); const d=dom.window.document;
const row=d.querySelector('tbody tr');
assert.equal(row.children.length,7);
assert.equal(row.querySelector('td code').textContent,name);
assert.equal(row.querySelector('td code').children.length,0);
const warning=[...d.querySelectorAll('li')].find(n=>n.textContent.startsWith('🟡 Module'));
assert.ok(warning);assert.equal(warning.querySelector('code').textContent,name);
assert.equal(warning.querySelector('code').children.length,0);
assert.equal(d.querySelectorAll('script,тег').length,0);
dom.window.close();
}
})().catch(e=>{console.error(e);process.exitCode=1;});
",
        &serde_json::json!(
            [
                "Имя_с|<тег>&`",
                "Имя_с_чертой|`текст`",
                "*Имя*|<тег>&[ссылка](адрес)",
                "Имя|~~текст~~_часть_",
                "Имя`текст",
                "Имя``текст",
                "`Имя`",
            ]
            .map(
                |name| serde_json::json!({"name": name, "markdown": render(&hostile_report_with_name(name))})
            )
        ),
    );
}
