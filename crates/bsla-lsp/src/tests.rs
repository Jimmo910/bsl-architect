use super::*;
use bsla_core::{Location, fs};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    io::{self, BufReader, Cursor, Read},
    time::Duration,
};

fn config(root: &Path) -> LspConfig {
    LspConfig {
        java: "java".into(),
        jar: "missing.jar".into(),
        jvm_args: vec![],
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(2),
        max_passes: 5,
        pipeline: 32,
        work_dir: root.join("work"),
    }
}
fn symbol(name: &str, line: u32, col: u32) -> Value {
    json!({"name":name,"kind":12,"range":{"start":{"line":line,"character":col},"end":{"line":line,"character":col+1}},"selectionRange":{"start":{"line":line,"character":col},"end":{"line":line,"character":col+1}}})
}
fn log(root: &Path) -> Value {
    let root = uri::root(root).unwrap_or_else(|_| root.to_path_buf());
    json!({"method":"window/logMessage","params":{"message":format!("Workspace {} is ready in 1 ms", root.display())}})
}
fn progress(token: Value, kind: &str) -> Value {
    json!({"method":"$/progress","params":{"token":token,"value":{"kind":kind}}})
}
fn site(root: &Path, file: &str, line: u32, col: u32) -> Value {
    let root = uri::root(root).unwrap_or_else(|_| root.to_path_buf());
    json!({"uri":uri::path_to_uri(&root.join(file)).unwrap(),"range":{"start":{"line":line,"character":col},"end":{"line":line,"character":col+1}}})
}
struct Scenario {
    now: Duration,
    events: VecDeque<(Duration, Value)>,
    sent: Vec<Value>,
    symbols: Value,
    passes: VecDeque<Value>,
    error: Option<Value>,
    wrong_id: bool,
    version: &'static str,
}
impl Scenario {
    fn new(root: &Path) -> Self {
        Self {
            now: Duration::ZERO,
            events: VecDeque::from([(Duration::ZERO, log(root))]),
            sent: vec![],
            symbols: json!([symbol("Сигнал", 0, 10)]),
            passes: VecDeque::new(),
            error: None,
            wrong_id: false,
            version: "1.1.0-rc.10",
        }
    }
}
impl Transport for Scenario {
    fn elapsed(&self) -> Duration {
        self.now
    }
    fn send(&mut self, message: &Value) -> Result<(), LspError> {
        self.sent.push(message.clone());
        if message.get("id").is_none() || message.get("method").is_none() {
            return Ok(());
        }
        let result = match message["method"].as_str().unwrap() {
            "initialize" => json!({"capabilities":{"positionEncoding":"utf-16"}}),
            "textDocument/documentSymbol" => self.symbols.clone(),
            "textDocument/references" => self.passes.pop_front().unwrap_or(json!([])),
            "shutdown" => Value::Null,
            _ => return Err(LspError::Protocol("Unexpected scenario method".into())),
        };
        let mut response = json!({"id":message["id"],"result":result});
        if self.wrong_id {
            response["id"] = json!(999);
        }
        if message["method"] == "textDocument/references" {
            if let Some(error) = &self.error {
                response = json!({"id":message["id"],"error":error});
            }
        }
        if message["method"] == "initialize" {
            self.events.push_front((self.now, response));
        } else {
            self.events.push_back((self.now, response));
        }
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Value>, LspError> {
        let deadline = self.now + timeout;
        if self.events.front().is_some_and(|(at, _)| *at <= deadline) {
            let (at, message) = self.events.pop_front().unwrap();
            self.now = self.now.max(at);
            Ok(Some(message))
        } else {
            self.now = deadline;
            Ok(None)
        }
    }
}
fn run(scenario: &mut Scenario, root: &Path, cfg: &LspConfig) -> Result<(LspIndex, CollectStats), LspError> {
    collect_with_transport(
        scenario,
        cfg,
        root,
        &[ModuleRequest {
            key: ModuleKey("П:CommonModule.Целевой".into()),
            rel_path: "Модуль.bsl".into(),
        }],
        scenario.version,
    )
}

#[test]
fn conditional_declarations_union_disjoint_overlapping_and_empty_references() {
    let dir = tempfile::tempdir().unwrap();
    fs::write_text(dir.path().join("Модуль.bsl"), "Итог();\nИтог();\nИтог();\n").unwrap();
    let a = site(dir.path(), "Модуль.bsl", 0, 0);
    let b = site(dir.path(), "Модуль.bsl", 1, 0);
    let c = site(dir.path(), "Модуль.bsl", 2, 0);
    for (first, second, lines) in [
        (json!([b, a]), json!([c]), vec![1, 2, 3]),
        (json!([b, a, b]), json!([c, b, a]), vec![1, 2, 3]),
        (json!([]), json!([c]), vec![3]),
        (json!([a]), json!([]), vec![1]),
        (json!([]), json!([]), vec![]),
    ] {
        for reverse in [false, true] {
            for pipeline in [1, 4] {
                let mut scenario = Scenario::new(dir.path());
                let mut symbols = vec![symbol("Итог", 1, 10), symbol("Итог", 5, 10)];
                if reverse {
                    symbols.reverse();
                }
                scenario.symbols = json!(symbols);
                scenario.passes =
                    VecDeque::from([first.clone(), second.clone(), first.clone(), second.clone()]);
                let mut cfg = config(dir.path());
                cfg.pipeline = pipeline;
                let result = run(&mut scenario, dir.path(), &cfg);
                assert_eq!(
                    result
                        .as_ref()
                        .map(|(_, stats)| &stats.unparsed)
                        .map_err(ToString::to_string),
                    Ok(&Vec::<bsla_core::UnparsedFile>::new())
                );
                let (index, stats) = result.unwrap();
                assert_eq!(stats.passes.len(), 2);
                assert_eq!(
                    index.symbols,
                    BTreeMap::from([("П:CommonModule.Целевой".into(), vec!["Итог".into()])])
                );
                assert_eq!(
                    index.references,
                    BTreeMap::from([(
                        "П:CommonModule.Целевой#Итог".into(),
                        lines
                            .iter()
                            .map(|line| Location {
                                file: "Модуль.bsl".into(),
                                line: *line,
                                col: 0,
                                end_col: 1,
                            })
                            .collect()
                    )])
                );
                let positions: Vec<_> = scenario
                    .sent
                    .iter()
                    .filter(|m| m["method"] == "textDocument/references")
                    .map(|m| m["params"]["position"].clone())
                    .collect();
                assert_eq!(
                    positions,
                    vec![
                        json!({"line":1,"character":10}),
                        json!({"line":5,"character":10}),
                        json!({"line":1,"character":10}),
                        json!({"line":5,"character":10})
                    ]
                );
                let serialized = serde_json::to_vec(&index).unwrap();
                assert_eq!(serde_json::from_slice::<LspIndex>(&serialized).unwrap(), index);
            }
        }
    }
}

#[test]
fn conditional_symbols_fold_names_and_request_an_identical_declaration_once() {
    let dir = tempfile::tempdir().unwrap();
    fs::write_text(dir.path().join("Модуль.bsl"), "Result();\nResult();\n").unwrap();
    let a = site(dir.path(), "Модуль.bsl", 0, 0);
    let b = site(dir.path(), "Модуль.bsl", 1, 0);
    for reverse in [false, true] {
        let mut scenario = Scenario::new(dir.path());
        let mut symbols = vec![
            symbol("Result", 0, 10),
            symbol("Other", 1, 10),
            symbol("RESULT", 5, 10),
            symbol("Result", 0, 10),
        ];
        if reverse {
            symbols.reverse();
        }
        scenario.symbols = json!(symbols);
        scenario.passes = VecDeque::from([
            json!([a]),
            json!([]),
            json!([b]),
            json!([a]),
            json!([]),
            json!([b]),
        ]);
        let (index, stats) = run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
        assert_eq!(stats.passes.len(), 2);
        assert_eq!(index.symbols["П:CommonModule.Целевой"], vec!["Result", "Other"]);
        assert_eq!(
            index.references,
            BTreeMap::from([
                (
                    "П:CommonModule.Целевой#Result".into(),
                    vec![
                        Location {
                            file: "Модуль.bsl".into(),
                            line: 1,
                            col: 0,
                            end_col: 1
                        },
                        Location {
                            file: "Модуль.bsl".into(),
                            line: 2,
                            col: 0,
                            end_col: 1
                        }
                    ]
                ),
                ("П:CommonModule.Целевой#Other".into(), vec![]),
            ])
        );
        assert_eq!(
            scenario
                .sent
                .iter()
                .filter(|m| m["method"] == "textDocument/references")
                .count(),
            6
        );
    }
}

#[test]
fn event_symbols_inside_regions_are_methods_and_request_references() {
    let dir = tempfile::tempdir().unwrap();
    fs::write_text(
        dir.path().join("Модуль.bsl"),
        "Процедура ПриСозданииНаСервере()\nКонецПроцедуры\n",
    )
    .unwrap();
    let mut scenario = Scenario::new(dir.path());
    let mut event = symbol("ПриСозданииНаСервере", 0, 10);
    event["kind"] = json!(24);
    let mut region = symbol("ОбработчикиСобытий", 0, 0);
    region["kind"] = json!(3);
    let mut variable = symbol("Переменная", 0, 0);
    variable["kind"] = json!(13);
    region["children"] = json!([event, variable]);
    scenario.symbols = json!([region]);
    let (index, _) = run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
    assert_eq!(
        index.symbols["П:CommonModule.Целевой"],
        vec!["ПриСозданииНаСервере"]
    );
    assert_eq!(
        index.references,
        BTreeMap::from([("П:CommonModule.Целевой#ПриСозданииНаСервере".into(), vec![])])
    );
    let requests: Vec<_> = scenario
        .sent
        .iter()
        .filter(|m| m["method"] == "textDocument/references")
        .map(|m| m["params"]["position"].clone())
        .collect();
    assert_eq!(requests, vec![json!({"line":0,"character":10}); 2]);
}

#[test]
fn repeated_passes_reject_early_empty_then_sort_deduplicate_and_preserve_names() {
    let dir = tempfile::tempdir().unwrap();
    fs::write_text(
        dir.path().join("Модуль.bsl"),
        "Процедура Сигнал() Экспорт\nКонецПроцедуры\n",
    )
    .unwrap();
    let a = site(dir.path(), "Модуль.bsl", 1, 0);
    let b = site(dir.path(), "Модуль.bsl", 0, 10);
    let outside = site(dir.path().parent().unwrap(), "outside.bsl", 0, 0);
    let mut scenario = Scenario::new(dir.path());
    let mut region = symbol("Область", 0, 0);
    region["kind"] = json!(3);
    let mut variable = symbol("Переменная", 1, 0);
    variable["kind"] = json!(13);
    region["children"] = json!([symbol("Сигнал", 0, 10), variable]);
    scenario.symbols = json!([region]);
    scenario.passes = VecDeque::from([json!([]), json!([a, b, a, outside]), json!([b, outside, a])]);
    let (index, stats) = run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
    assert_eq!(stats.passes.len(), 3);
    assert_eq!(stats.outside_root, 1);
    assert_eq!(index.server_version, "1.1.0-rc.10");
    assert_eq!(
        index.symbols,
        BTreeMap::from([("П:CommonModule.Целевой".into(), vec!["Сигнал".into()])])
    );
    assert_eq!(
        index.references["П:CommonModule.Целевой#Сигнал"],
        vec![
            Location {
                file: "Модуль.bsl".into(),
                line: 1,
                col: 10,
                end_col: 11,
            },
            Location {
                file: "Модуль.bsl".into(),
                line: 2,
                col: 0,
                end_col: 1,
            }
        ]
    );
    let init = &scenario.sent[0];
    assert_eq!(init["params"]["processId"], std::process::id());
    assert_eq!(
        init["params"]["rootUri"],
        uri::path_to_uri(&uri::root(dir.path()).unwrap()).unwrap()
    );
    assert_eq!(init["params"]["capabilities"]["window"]["workDoneProgress"], true);
    assert_eq!(
        init["params"]["capabilities"]["textDocument"]["documentSymbol"]["hierarchicalDocumentSymbolSupport"],
        true
    );
    let request = scenario
        .sent
        .iter()
        .find(|value| value["method"] == "textDocument/references")
        .unwrap();
    assert_eq!(request["params"]["position"], json!({"line":0,"character":10}));
    assert_eq!(request["params"]["context"]["includeDeclaration"], false);
}
#[test]
fn progress_requires_all_tokens_and_one_second_without_messages() {
    let dir = tempfile::tempdir().unwrap();
    let mut scenario = Scenario::new(dir.path());
    scenario.version = "1.0.7";
    scenario.events = VecDeque::from([
        (Duration::ZERO, progress(json!(1), "begin")),
        (Duration::ZERO, progress(json!("two"), "begin")),
        (Duration::ZERO, progress(json!(1), "end")),
        (Duration::from_millis(1500), progress(json!("two"), "end")),
        (
            Duration::from_millis(1900),
            json!({"method":"window/logMessage","params":{"message":"still working"}}),
        ),
    ]);
    let (_, stats) = run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
    assert_eq!(stats.ready_after, Duration::from_millis(2900));
    assert_eq!(stats.passes.len(), 2);
}
#[test]
fn server_requests_receive_results_with_original_ids() {
    let dir = tempfile::tempdir().unwrap();
    let mut scenario = Scenario::new(dir.path());
    for event in [
        json!({"id":"p","method":"window/workDoneProgress/create","params":{"token":"p"}}),
        json!({"id":72,"method":"client/registerCapability","params":{}}),
        json!({"id":73,"method":"workspace/configuration","params":{"items":[{"section":"x"},{"section":"y"}]}}),
        json!({"id":74,"method":"unsupported","params":{}}),
    ] {
        scenario.events.push_front((Duration::ZERO, event));
    }
    run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
    for expected in [
        json!({"jsonrpc":"2.0","id":"p","result":null}),
        json!({"jsonrpc":"2.0","id":72,"result":null}),
        json!({"jsonrpc":"2.0","id":73,"result":[null,null]}),
    ] {
        assert!(scenario.sent.contains(&expected), "Missing response {expected}");
    }
    assert_eq!(
        scenario.sent.iter().find(|value| value["id"] == 74).unwrap()["error"]["code"],
        -32601
    );
}
#[test]
fn log_for_other_workspace_and_unfinished_progress_do_not_unlock() {
    for events in [
        vec![log(Path::new("/another"))],
        vec![progress(json!(1), "begin")],
        vec![],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut scenario = Scenario::new(dir.path());
        scenario.events = events.into_iter().map(|event| (Duration::ZERO, event)).collect();
        assert!(matches!(
            run(&mut scenario, dir.path(), &config(dir.path())),
            Err(LspError::ReadinessTimeout)
        ));
        assert_eq!(scenario.now, Duration::from_secs(10));
        assert_eq!(scenario.sent.len(), 2);
    }
}
#[test]
fn rpc_error_is_not_an_empty_index() {
    let dir = tempfile::tempdir().unwrap();
    let mut scenario = Scenario::new(dir.path());
    scenario.error = Some(json!({"code":-32603,"message":"Document content is not available"}));
    match run(&mut scenario, dir.path(), &config(dir.path())) {
        Err(LspError::Rpc { code, message }) => {
            assert_eq!(code, -32603);
            assert_eq!(message, "Document content is not available");
        }
        other => panic!("Unexpected result {other:?}"),
    }
}
#[test]
fn mismatched_response_id_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let mut scenario = Scenario::new(dir.path());
    scenario.wrong_id = true;
    assert!(matches!(
        run(&mut scenario, dir.path(), &config(dir.path())),
        Err(LspError::Protocol(_))
    ));
}
#[test]
fn unstable_index_and_pass_limit_fail() {
    let dir = tempfile::tempdir().unwrap();
    let mut scenario = Scenario::new(dir.path());
    let mut cfg = config(dir.path());
    cfg.max_passes = 1;
    assert!(matches!(
        run(&mut scenario, dir.path(), &cfg),
        Err(LspError::Unstable(1))
    ));
    cfg.max_passes = 0;
    assert!(matches!(
        run(&mut Scenario::new(dir.path()), dir.path(), &cfg),
        Err(LspError::Unstable(0))
    ));
}
#[test]
fn symbols_are_sorted_by_declaration_position_in_both_dialects() {
    let dir = tempfile::tempdir().unwrap();
    let mut scenario = Scenario::new(dir.path());
    let mut region = symbol("Область", 0, 0);
    region["kind"] = json!(3);
    region["children"] = json!([symbol("Русский", 2, 10)]);
    scenario.symbols = json!([symbol("English", 20, 9), region]);
    let (index, _) = run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
    assert_eq!(
        index.symbols["П:CommonModule.Целевой"],
        vec!["Русский", "English"]
    );
    assert_eq!(index.references.len(), 2);
}
#[test]
fn malformed_symbols_and_locations_fail_instead_of_disappearing() {
    let dir = tempfile::tempdir().unwrap();
    let mut scenario = Scenario::new(dir.path());
    scenario.symbols = json!({"bad":1});
    assert!(matches!(
        run(&mut scenario, dir.path(), &config(dir.path())),
        Err(LspError::Protocol(_))
    ));
    let mut scenario = Scenario::new(dir.path());
    scenario.passes.push_back(
        json!([{"uri":uri::path_to_uri(&uri::root(dir.path()).unwrap().join("Модуль.bsl")).unwrap()}]),
    );
    assert!(matches!(
        run(&mut scenario, dir.path(), &config(dir.path())),
        Err(LspError::Protocol(_))
    ));
}
#[test]
fn single_cr_and_utf16_positions_use_core_line_index() {
    let dir = tempfile::tempdir().unwrap();
    fs::write_text(dir.path().join("Модуль.bsl"), "А\r😀Сигнал\r\nСигнал").unwrap();
    let mut scenario = Scenario::new(dir.path());
    let locations = json!([
        site(dir.path(), "Модуль.bsl", 1, 1),
        site(dir.path(), "Модуль.bsl", 2, 0)
    ]);
    scenario.passes = VecDeque::from([locations.clone(), locations]);
    let (index, _) = run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
    assert_eq!(
        index.references["П:CommonModule.Целевой#Сигнал"],
        vec![
            Location {
                file: "Модуль.bsl".into(),
                line: 2,
                col: 2,
                end_col: 3,
            },
            Location {
                file: "Модуль.bsl".into(),
                line: 3,
                col: 0,
                end_col: 1,
            }
        ]
    );
}
#[test]
fn relative_modules_cannot_escape_revision() {
    let dir = tempfile::tempdir().unwrap();
    for path in ["../x.bsl", "/x.bsl", "x\\y.bsl"] {
        let result = collect_with_transport(
            &mut Scenario::new(dir.path()),
            &config(dir.path()),
            dir.path(),
            &[ModuleRequest {
                key: ModuleKey("П:Configuration".into()),
                rel_path: path.into(),
            }],
            "rc",
        );
        assert!(matches!(result, Err(LspError::Protocol(_))));
    }
}

#[cfg(windows)]
#[test]
fn windows_rooted_and_prefixed_paths_are_rejected_before_join() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!Path::new("/x.bsl").is_absolute());
    for path in ["/x.bsl", "E:x.bsl", "E:/x.bsl"] {
        let mut scenario = Scenario::new(dir.path());
        let result = collect_with_transport(
            &mut scenario,
            &config(dir.path()),
            dir.path(),
            &[ModuleRequest {
                key: ModuleKey("П:Configuration".into()),
                rel_path: path.into(),
            }],
            "1.1.0-rc.10",
        );
        assert!(matches!(result, Err(LspError::Protocol(_))));
        assert_eq!(scenario.sent, Vec::<Value>::new());
    }
}
#[test]
fn file_uris_roundtrip_cyrillic_space_reserved_windows_unc_and_nfd() {
    for (path, expected) in [
        (
            "/repo/Мой файл.bsl",
            "file:///repo/%D0%9C%D0%BE%D0%B9%20%D1%84%D0%B0%D0%B9%D0%BB.bsl",
        ),
        (
            "E:\\Мой файл.bsl",
            "file:///E:/%D0%9C%D0%BE%D0%B9%20%D1%84%D0%B0%D0%B9%D0%BB.bsl",
        ),
        ("/repo/100%25#?.bsl", "file:///repo/100%2525%23%3F.bsl"),
        ("//server/share/a.bsl", "file://server/share/a.bsl"),
        (
            "\\\\?\\E:\\Мой файл.bsl",
            "file:///E:/%D0%9C%D0%BE%D0%B9%20%D1%84%D0%B0%D0%B9%D0%BB.bsl",
        ),
        ("\\\\?\\UNC\\server\\share\\a.bsl", "file://server/share/a.bsl"),
        ("/repo/и\u{306}.bsl", "file:///repo/%D0%B8%CC%86.bsl"),
    ] {
        let encoded = uri::path_to_uri(Path::new(path)).unwrap();
        assert_eq!(encoded, expected);
        assert_eq!(
            uri::uri_to_path(&encoded).unwrap(),
            PathBuf::from(uri::spelling(Path::new(path)))
        );
    }
    assert!(matches!(
        uri::uri_to_path("https://example.com/a"),
        Err(LspError::Protocol(_))
    ));
    assert_eq!(
        uri::relative(Path::new("/r/й"), "file:///r/%D0%B8%CC%86/a.bsl").unwrap(),
        Some("a.bsl".into())
    );
    assert_eq!(
        uri::relative(Path::new("/repo"), "file:///repository/a.bsl").unwrap(),
        None
    );
    assert_eq!(
        uri::relative(Path::new("/repo"), "file:///repo/%2E%2E/a.bsl").unwrap(),
        None
    );
}
struct Chunks {
    data: Cursor<Vec<u8>>,
    size: usize,
}
impl Read for Chunks {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let limit = buffer.len().min(self.size);
        self.data.read(&mut buffer[..limit])
    }
}
#[test]
fn frames_survive_every_chunk_size_and_multiple_messages() {
    let a = json!({"id":1,"result":"Кириллица 😀"});
    let b = json!({"method":"exit"});
    let mut bytes = b"[INFO] startup\n".to_vec();
    wire::write_frame(&mut bytes, &a).unwrap();
    wire::write_frame(&mut bytes, &b).unwrap();
    for size in 1..=bytes.len() {
        let mut reader = BufReader::with_capacity(
            7,
            Chunks {
                data: Cursor::new(bytes.clone()),
                size,
            },
        );
        assert_eq!(wire::read_frame(&mut reader).unwrap(), a);
        assert_eq!(wire::read_frame(&mut reader).unwrap(), b);
        assert!(matches!(wire::read_frame(&mut reader), Err(LspError::Stream(_))));
    }
}
#[test]
fn bad_frames_and_truncated_streams_are_errors() {
    for bytes in [
        b"Content-Length: bad\r\n\r\n".as_slice(),
        b"Content-Length: 3\r\n\r\n{",
        b"Content-Length: 1\r\n\r\nx",
        b"Content-Length: 999999999\r\n\r\n",
        b"Content-Length: 1\r\nContent-Length: 2\r\n\r\n{}",
    ] {
        assert!(wire::read_frame(&mut Cursor::new(bytes)).is_err());
    }
}
fn index(sites: &[(&str, u32)]) -> LspIndex {
    LspIndex {
        server_version: "rc".into(),
        symbols: BTreeMap::from([("key".into(), vec!["Метод".into()])]),
        references: BTreeMap::from([(
            "key#Метод".into(),
            sites
                .iter()
                .map(|(file, line)| Location {
                    file: (*file).into(),
                    line: *line,
                    col: 0,
                    end_col: 1,
                })
                .collect(),
        )]),
    }
}
#[test]
fn merge_runs_filters_component_prefixes_and_deduplicates() {
    let prod = index(&[("production/a", 1), ("tests/a", 99), ("tests-extra/a", 2)]);
    let tests = index(&[
        ("tests/a", 3),
        ("tests/a", 3),
        ("production/a", 9),
        ("tests-extra/a", 9),
    ]);
    let merged = merge_runs(prod, tests, &["tests/".into()]);
    assert_eq!(
        merged,
        index(&[("production/a", 1), ("tests-extra/a", 2), ("tests/a", 3)])
    );
    let cached = merged
        .references(
            Path::new("/"),
            &[ModuleRequest {
                key: ModuleKey("key".into()),
                rel_path: "a".into(),
            }],
        )
        .unwrap();
    assert_eq!(cached, merged);

    let mut prod = index(&[("production/a", 1), ("tests/a", 99)]);
    let mut tests = index(&[("tests/a", 3), ("tests/a", 3), ("production/a", 9)]);
    prod.symbols = BTreeMap::from([("key".into(), vec!["Итог".into()])]);
    tests.symbols = BTreeMap::from([("key".into(), vec!["ИТОГ".into()])]);
    let prod_sites = prod.references.into_values().next().unwrap();
    prod.references = BTreeMap::from([("key#Итог".into(), prod_sites)]);
    let test_sites = tests.references.into_values().next().unwrap();
    tests.references = BTreeMap::from([("key#ИТОГ".into(), test_sites)]);
    let mut expected = index(&[("production/a", 1), ("tests/a", 3)]);
    expected.symbols = BTreeMap::from([("key".into(), vec!["Итог".into()])]);
    let sites = expected.references.into_values().next().unwrap();
    expected.references = BTreeMap::from([("key#Итог".into(), sites)]);
    assert_eq!(merge_runs(prod, tests, &["tests".into()]), expected);
}
#[test]
fn workspace_outside_revision_is_rejected_before_launch() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("nested")).unwrap();
    assert!(matches!(
        collect(&config(dir.path()), &dir.path().join("nested"), dir.path(), &[]),
        Err(LspError::Protocol(_))
    ));
}

#[test]
fn nested_workspace_queries_only_its_modules_but_keeps_revision_locations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let workspace = root.join("Рабочий");
    for file in [
        "Рабочий/Модуль.bsl",
        "Рабочий-копия/Модуль.bsl",
        "Тесты/Модуль.bsl",
        "Чужой.bsl",
    ] {
        fs::write_text(root.join(file), "Сигнал();\n").unwrap();
    }
    let mut scenario = Scenario::new(&workspace);
    scenario.events.push_back((
        Duration::ZERO,
        json!({"id":73,"method":"workspace/workspaceFolders"}),
    ));
    let locations = json!([
        site(root, "Рабочий/Модуль.bsl", 0, 0),
        site(root, "Тесты/Модуль.bsl", 0, 0),
        site(root, "../outside.bsl", 0, 0)
    ]);
    scenario.passes = VecDeque::from([locations.clone(), locations]);
    let modules: Vec<_> = ["Рабочий", "Рабочий-копия", "Тесты"]
        .into_iter()
        .map(|project| ModuleRequest {
            key: ModuleKey::new(project, "CommonModule.Модуль", None),
            rel_path: format!("{project}/Модуль.bsl"),
        })
        .collect();
    let (index, stats) = collect_workspace_with_transport(
        &mut scenario,
        &config(root),
        root,
        &workspace,
        &modules,
        "1.1.0-rc.10",
    )
    .unwrap();
    assert_eq!(
        index.symbols,
        BTreeMap::from([(modules[0].key.0.clone(), vec!["Сигнал".into()])])
    );
    assert_eq!(
        index.references,
        BTreeMap::from([(
            format!("{}#Сигнал", modules[0].key.0),
            vec![
                Location {
                    file: "Рабочий/Модуль.bsl".into(),
                    line: 1,
                    col: 0,
                    end_col: 1
                },
                Location {
                    file: "Тесты/Модуль.bsl".into(),
                    line: 1,
                    col: 0,
                    end_col: 1
                },
            ],
        )])
    );
    assert_eq!(stats.outside_root, 1);
    let workspace_uri = uri::path_to_uri(&uri::root(&workspace).unwrap()).unwrap();
    assert_eq!(scenario.sent[0]["params"]["rootUri"], workspace_uri);
    let folders = json!([{"uri":workspace_uri,"name":"revision"}]);
    assert_eq!(scenario.sent[0]["params"]["workspaceFolders"], folders);
    assert_eq!(
        scenario.sent.iter().find(|m| m["id"] == 73).unwrap()["result"],
        folders
    );
    let requests: Vec<_> = scenario
        .sent
        .iter()
        .filter(|m| m["method"] == "textDocument/documentSymbol")
        .collect();
    assert_eq!(requests.len(), 2);
    for request in requests {
        assert_eq!(
            request["params"]["textDocument"]["uri"],
            uri::path_to_uri(&uri::root(root).unwrap().join(&modules[0].rel_path)).unwrap()
        );
    }
}

#[test]
fn nested_workspace_does_not_accept_revision_readiness_log() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("Рабочий");
    std::fs::create_dir(&workspace).unwrap();
    let mut scenario = Scenario::new(dir.path());
    let result = collect_workspace_with_transport(
        &mut scenario,
        &config(dir.path()),
        dir.path(),
        &workspace,
        &[],
        "1.1.0-rc.10",
    );
    assert!(matches!(result, Err(LspError::ReadinessTimeout)));
    assert_eq!(scenario.now, Duration::from_secs(10));
}

#[cfg(unix)]
#[test]
fn workspace_symlink_cannot_escape_revision() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("linked")).unwrap();
    assert!(matches!(
        collect(&config(dir.path()), dir.path(), &dir.path().join("linked"), &[]),
        Err(LspError::Protocol(_))
    ));
}

#[test]
fn shutdown_uses_valid_lsp_id_and_sends_exit() {
    let dir = tempfile::tempdir().unwrap();
    let mut scenario = Scenario::new(dir.path());
    scenario.events.clear();
    client::shutdown(&mut scenario, Duration::from_secs(1)).unwrap();
    assert_eq!(
        scenario.sent,
        vec![
            json!({"jsonrpc":"2.0","id":2147483647,"method":"shutdown","params":null}),
            json!({"jsonrpc":"2.0","method":"exit","params":null})
        ]
    );
}

#[test]
fn request_timeout_and_stream_failure_are_distinct() {
    struct Failed {
        now: Duration,
        eof: bool,
    }
    impl Transport for Failed {
        fn send(&mut self, _: &Value) -> Result<(), LspError> {
            Ok(())
        }
        fn elapsed(&self) -> Duration {
            self.now
        }
        fn receive(&mut self, timeout: Duration) -> Result<Option<Value>, LspError> {
            self.now += timeout;
            if self.eof {
                Err(LspError::Stream("End of stdout".into()))
            } else {
                Ok(None)
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    for eof in [true, false] {
        let result = collect_with_transport(
            &mut Failed {
                now: Duration::ZERO,
                eof,
            },
            &config(dir.path()),
            dir.path(),
            &[],
            "rc",
        );
        if eof {
            assert!(matches!(result, Err(LspError::Stream(_))));
        } else {
            assert!(matches!(result, Err(LspError::ReadinessTimeout)));
        }
    }
}

#[test]
fn rc10_waits_for_ready_log_after_progress_even_with_empty_responses() {
    let dir = tempfile::tempdir().unwrap();
    for ready_log in [false, true] {
        let mut scenario = Scenario::new(dir.path());
        scenario.events = VecDeque::from([
            (Duration::ZERO, progress(json!(1), "begin")),
            (Duration::ZERO, progress(json!(1), "end")),
        ]);
        if ready_log {
            scenario
                .events
                .push_back((Duration::from_secs(3), log(dir.path())));
            let (_, stats) = run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
            assert_eq!(stats.ready_after, Duration::from_secs(3));
            assert_eq!(stats.passes.len(), 2);
        } else {
            assert!(matches!(
                run(&mut scenario, dir.path(), &config(dir.path())),
                Err(LspError::ReadinessTimeout)
            ));
            assert_eq!(scenario.sent.len(), 2);
        }
    }
}

#[test]
fn unreadable_source_preserves_valid_locations_and_reports_relative_unparsed() {
    let dir = tempfile::tempdir().unwrap();
    fs::write_text(dir.path().join("А.bsl"), "Сигнал()").unwrap();
    std::fs::write(dir.path().join("Б.bsl"), [0xff]).unwrap();
    let mut scenario = Scenario::new(dir.path());
    let sites = json!([
        site(dir.path(), "А.bsl", 0, 0),
        site(dir.path(), "Б.bsl", 0, 0),
        site(dir.path(), "Б.bsl", 0, 0)
    ]);
    scenario.passes = VecDeque::from([sites.clone(), sites]);
    let (index, stats) = run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
    assert_eq!(
        index.references["П:CommonModule.Целевой#Сигнал"],
        vec![Location {
            file: "А.bsl".into(),
            line: 1,
            col: 0,
            end_col: 1,
        }]
    );
    assert_eq!(
        stats.unparsed,
        vec![bsla_core::UnparsedFile {
            file: "Б.bsl".into(),
            line: None,
            reason: "Invalid UTF-8 in source file".into()
        }]
    );
}

#[test]
fn nfd_files_are_opened_by_actual_spelling_but_locations_are_nfc() {
    let dir = tempfile::tempdir().unwrap();
    let raw = "и\u{306}.bsl";
    fs::write_text(dir.path().join(raw), "😀Сигнал()").unwrap();
    if !dir.path().join("й.bsl").exists() {
        fs::write_text(dir.path().join("й.bsl"), "XСигнал()").unwrap();
    }
    let mut scenario = Scenario::new(dir.path());
    let locations = json!([site(dir.path(), raw, 0, 1)]);
    scenario.passes = VecDeque::from([locations.clone(), locations]);
    let request = ModuleRequest {
        key: ModuleKey("П:CommonModule.Целевой".into()),
        rel_path: raw.into(),
    };
    let (index, stats) = collect_with_transport(
        &mut scenario,
        &config(dir.path()),
        dir.path(),
        &[request],
        "1.1.0-rc.10",
    )
    .unwrap();
    assert_eq!(stats.unparsed, vec![]);
    assert_eq!(
        index.references["П:CommonModule.Целевой#Сигнал"],
        vec![Location {
            file: "й.bsl".into(),
            line: 1,
            col: 2,
            end_col: 3,
        }]
    );
    let requested = scenario
        .sent
        .iter()
        .find(|value| value["method"] == "textDocument/documentSymbol")
        .unwrap();
    assert!(
        requested["params"]["textDocument"]["uri"]
            .as_str()
            .unwrap()
            .ends_with("%D0%B8%CC%86.bsl")
    );
}

#[cfg(unix)]
#[test]
fn symlink_to_external_file_is_counted_and_never_read() {
    let root = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    fs::write_text(external.path().join("Модуль.bsl"), "Сигнал()").unwrap();
    std::os::unix::fs::symlink(external.path(), root.path().join("Общий")).unwrap();
    let mut scenario = Scenario::new(root.path());
    let sites = json!([site(root.path(), "Общий/Модуль.bsl", 0, 0)]);
    scenario.passes = VecDeque::from([sites.clone(), sites]);
    let (index, stats) = run(&mut scenario, root.path(), &config(root.path())).unwrap();
    assert_eq!(stats.outside_root, 1);
    assert_eq!(stats.unparsed, vec![]);
    assert_eq!(index.references["П:CommonModule.Целевой#Сигнал"], vec![]);
}

#[test]
fn recorded_provider_filters_requested_modules_like_live_algorithm() {
    let dir = tempfile::tempdir().unwrap();
    let requests = [
        ModuleRequest {
            key: ModuleKey("А".into()),
            rel_path: "А.bsl".into(),
        },
        ModuleRequest {
            key: ModuleKey("Б".into()),
            rel_path: "Б.bsl".into(),
        },
    ];
    let cfg = config(dir.path());
    let (recorded, _) = collect_with_transport(
        &mut Scenario::new(dir.path()),
        &cfg,
        dir.path(),
        &requests,
        "1.1.0-rc.10",
    )
    .unwrap();
    for modules in [&requests[..1], &requests[..0]] {
        let (live, _) = collect_with_transport(
            &mut Scenario::new(dir.path()),
            &cfg,
            dir.path(),
            modules,
            "1.1.0-rc.10",
        )
        .unwrap();
        assert_eq!(recorded.references(dir.path(), modules).unwrap(), live);
    }
}

#[test]
fn malformed_symbol_elements_are_protocol_errors_including_non_methods() {
    let dir = tempfile::tempdir().unwrap();
    for symbols in [
        json!([{"name":"Сигнал"}]),
        json!([null]),
        json!([{"kind":13}]),
        json!([{"kind":12,"name":"Сигнал","selectionRange":{"start":{"line":0,"character":0}}}]),
    ] {
        let mut scenario = Scenario::new(dir.path());
        scenario.symbols = symbols;
        assert!(matches!(
            run(&mut scenario, dir.path(), &config(dir.path())),
            Err(LspError::Protocol(_))
        ));
    }
}

#[test]
fn extreme_public_timeouts_return_error_without_unwinding() {
    let dir = tempfile::tempdir().unwrap();
    for startup in [false, true] {
        let mut cfg = config(dir.path());
        if startup {
            cfg.startup_timeout = Duration::MAX;
        } else {
            cfg.request_timeout = Duration::MAX;
        }
        let mut scenario = Scenario::new(dir.path());
        scenario.now = Duration::from_secs(1);
        assert!(matches!(
            run(&mut scenario, dir.path(), &cfg),
            Err(LspError::Protocol(_))
        ));
    }
}

#[test]
fn ready_logs_normalize_extended_drive_and_unc_paths_on_both_sides() {
    for (root, logged) in [
        (r"E:\repo", r"\\?\E:\repo"),
        (r"\\server\share\repo", r"\\?\UNC\server\share\repo"),
    ] {
        assert!(client::ready_log_matches(
            &format!("Workspace {logged} is ready in 5 ms"),
            Path::new(root)
        ));
        assert!(!client::ready_log_matches(
            &format!("Workspace {logged}-other is ready"),
            Path::new(root)
        ));
    }
}

#[test]
fn three_passes_require_consecutive_equality() {
    let dir = tempfile::tempdir().unwrap();
    fs::write_text(dir.path().join("А.bsl"), "Сигнал()").unwrap();
    for stable in [false, true] {
        let mut cfg = config(dir.path());
        cfg.max_passes = 3;
        let mut scenario = Scenario::new(dir.path());
        let b = json!([site(dir.path(), "А.bsl", 0, 0)]);
        scenario.passes = VecDeque::from([json!([]), b.clone(), if stable { b } else { json!([]) }]);
        let result = run(&mut scenario, dir.path(), &cfg);
        if stable {
            let (index, stats) = result.unwrap();
            assert_eq!(stats.passes.len(), 3);
            assert_eq!(
                index.references["П:CommonModule.Целевой#Сигнал"],
                vec![Location {
                    file: "А.bsl".into(),
                    line: 1,
                    col: 0,
                    end_col: 1,
                }]
            );
        } else {
            assert!(matches!(result, Err(LspError::Unstable(3))));
        }
    }
}

#[test]
fn header_without_newline_is_rejected_before_reading_unbounded_input() {
    let bytes = vec![b'x'; wire::MAX_HEADER * 2];
    let mut input = Cursor::new(bytes);
    assert!(matches!(wire::read_frame(&mut input), Err(LspError::Protocol(_))));
    assert_eq!(input.position(), (wire::MAX_HEADER + 1) as u64);
}

#[test]
fn reference_ranges_translate_both_ends_and_clip_multiline_to_start_line() {
    let dir = tempfile::tempdir().unwrap();
    fs::write_text(dir.path().join("Модуль.bsl"), "😀Сигнал😀\rДалее\r\nКонец").unwrap();
    // The server counts Unicode characters. The index and Location use UTF-16 units.
    for (start, end, expected) in [
        ((0, 1), (0, 8), (1, 2, 10)),
        ((0, 1), (0, 4), (1, 2, 5)),
        ((0, 1), (1, 2), (1, 2, 10)),
        ((1, 1), (2, 1), (2, 1, 5)),
        ((0, 8), (0, 8), (1, 10, 10)),
    ] {
        let mut location = site(dir.path(), "Модуль.bsl", start.0, start.1);
        location["range"]["end"] = json!({"line": end.0, "character": end.1});
        let mut scenario = Scenario::new(dir.path());
        scenario.passes = VecDeque::from([json!([location.clone()]), json!([location])]);
        let (index, _) = run(&mut scenario, dir.path(), &config(dir.path())).unwrap();
        assert_eq!(
            index.references["П:CommonModule.Целевой#Сигнал"],
            vec![Location {
                file: "Модуль.bsl".into(),
                line: expected.0,
                col: expected.1,
                end_col: expected.2,
            }]
        );
    }
}

#[test]
fn missing_reversed_or_outside_reference_range_end_is_a_protocol_error() {
    let dir = tempfile::tempdir().unwrap();
    fs::write_text(dir.path().join("Модуль.bsl"), "Сигнал()").unwrap();
    for end in [
        Value::Null,
        json!({"line":0,"character":0}),
        json!({"line":0,"character":99}),
        json!({"line":1,"character":0}),
    ] {
        let mut location = site(dir.path(), "Модуль.bsl", 0, 1);
        location["range"]["end"] = end;
        let mut scenario = Scenario::new(dir.path());
        scenario.passes.push_back(json!([location]));
        assert!(matches!(
            run(&mut scenario, dir.path(), &config(dir.path())),
            Err(LspError::Protocol(_))
        ));
    }
}

#[test]
fn release_profile_allows_unwind_and_child_cleanup() {
    // The test harness always unwinds, so check the production profile too.
    let manifest = fs::read_text(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml")).unwrap();
    let release = manifest
        .split_once("[profile.release]")
        .unwrap()
        .1
        .split("\n[")
        .next()
        .unwrap();
    assert_eq!(
        release
            .lines()
            .find(|line| line.trim_start().starts_with("panic")),
        None
    );
}

struct WindowScenario {
    inner: Scenario,
    windows: Vec<(String, usize)>,
    fail: bool,
    omit: bool,
}
impl Transport for WindowScenario {
    fn send(&mut self, message: &Value) -> Result<(), LspError> {
        self.inner.send(message)
    }
    fn send_window_timeout(&mut self, messages: &[Value], _: Duration) -> Result<(), LspError> {
        let method = messages[0]["method"].as_str().unwrap().to_owned();
        self.windows.push((method.clone(), messages.len()));
        let offset = self.inner.events.len();
        for message in messages {
            self.inner.send(message)?;
            if method == "textDocument/references" {
                let line = message["params"]["position"]["line"].as_u64().unwrap();
                let location = json!({"uri":message["params"]["textDocument"]["uri"], "range":{"start":{"line":line,"character":0},"end":{"line":line,"character":1}}});
                self.inner.events.back_mut().unwrap().1["result"] = json!([location, location]);
            }
        }
        if method.starts_with("textDocument/") {
            let mut responses = self.inner.events.split_off(offset);
            if method == "textDocument/references" && self.fail {
                let middle = responses.len() / 2;
                let response = &mut responses[middle].1;
                *response = json!({"id":response["id"],"error":{"code":-32603,"message":"Window error"}});
            }
            if method == "textDocument/references" && self.omit {
                responses.pop_back();
            }
            // Inject server requests before and between out-of-order responses.
            self.inner.events.push_back((
                self.inner.now,
                json!({"id":"configuration","method":"workspace/configuration","params":{"items":[{},{}]}}),
            ));
            while let Some(response) = responses.pop_back() {
                self.inner.events.push_back(response);
                self.inner.events.push_back((
                    self.inner.now,
                    json!({"id":"progress","method":"window/workDoneProgress/create","params":{"token":42}}),
                ));
            }
        }
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Value>, LspError> {
        self.inner.receive(timeout)
    }
    fn elapsed(&self) -> Duration {
        self.inner.elapsed()
    }
}

#[test]
fn pipeline_windows_reorder_responses_without_changing_index_or_readiness() {
    let dir = tempfile::tempdir().unwrap();
    let modules: Vec<_> = (0..35)
        .map(|number| {
            let rel_path = format!("Проект/Модуль{number}.bsl");
            fs::write_text(dir.path().join(&rel_path), "А\nБ\nВ\n").unwrap();
            ModuleRequest {
                key: ModuleKey(format!("Проект:CommonModule.Модуль{number}")),
                rel_path,
            }
        })
        .collect();
    let names = ["Первый", "Второй", "Третий"];
    let expected = LspIndex {
        server_version: "1.1.0-rc.10".into(),
        symbols: modules
            .iter()
            .map(|module| (module.key.0.clone(), names.map(str::to_owned).into()))
            .collect(),
        references: modules
            .iter()
            .flat_map(|module| {
                names.iter().enumerate().map(move |(line, name)| {
                    (
                        format!("{}#{name}", module.key.0),
                        vec![Location {
                            file: module.rel_path.clone(),
                            line: line as u32 + 1,
                            col: 0,
                            end_col: 1,
                        }],
                    )
                })
            })
            .collect(),
    };
    for pipeline in [1, 8, 32] {
        for failure in [0, 1, 2] {
            let mut cfg = config(dir.path());
            cfg.pipeline = pipeline;
            let mut inner = Scenario::new(dir.path());
            inner.symbols = json!(
                names
                    .iter()
                    .enumerate()
                    .map(|(line, name)| symbol(name, line as u32, 0))
                    .collect::<Vec<_>>()
            );
            let mut scenario = WindowScenario {
                inner,
                windows: vec![],
                fail: failure == 1,
                omit: failure == 2,
            };
            let result = collect_with_transport(&mut scenario, &cfg, dir.path(), &modules, "1.1.0-rc.10");
            match failure {
                0 => {
                    let (index, stats) = result.unwrap();
                    assert_eq!(index, expected);
                    assert_eq!(stats.passes.len(), 2);
                    assert_eq!(stats.ready_after, Duration::ZERO);
                    assert_eq!(stats.outside_root, 0);
                    assert_eq!(stats.unparsed, vec![]);
                    for method in ["textDocument/documentSymbol", "textDocument/references"] {
                        let sizes: Vec<_> = scenario
                            .windows
                            .iter()
                            .filter(|(name, _)| name == method)
                            .map(|(_, size)| *size)
                            .collect();
                        let count: usize = if method.ends_with("documentSymbol") {
                            35
                        } else {
                            105
                        };
                        let expected_sizes: Vec<_> = (0..count)
                            .collect::<Vec<_>>()
                            .chunks(pipeline as usize)
                            .map(<[usize]>::len)
                            .collect();
                        assert_eq!(sizes, expected_sizes.repeat(2));
                    }
                    let replies = scenario
                        .inner
                        .sent
                        .iter()
                        .filter(|message| message["id"] == "configuration")
                        .map(|message| message["result"].clone())
                        .collect::<Vec<_>>();
                    assert_eq!(replies, vec![json!([null, null]); scenario.windows.len() - 1]);
                }
                1 => assert!(
                    matches!(result, Err(LspError::Rpc {code: -32603, ref message}) if message == "Window error")
                ),
                2 => {
                    assert!(
                        matches!(result, Err(LspError::RequestTimeout(ref method)) if method == "textDocument/references")
                    );
                    assert_eq!(scenario.inner.now, cfg.request_timeout);
                }
                _ => unreachable!(),
            }
        }
    }
}

#[test]
fn pipeline_zero_is_rejected_before_sending_requests() {
    let dir = tempfile::tempdir().unwrap();
    let mut scenario = Scenario::new(dir.path());
    let mut cfg = config(dir.path());
    cfg.pipeline = 0;
    assert!(matches!(
        run(&mut scenario, dir.path(), &cfg),
        Err(LspError::Protocol(_))
    ));
    assert_eq!(scenario.sent, Vec::<Value>::new());
}

#[test]
fn window_is_one_write_with_individually_decodable_utf8_frames() {
    #[derive(Default)]
    struct Writer {
        writes: usize,
        flushes: usize,
        bytes: Vec<u8>,
    }
    impl io::Write for Writer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.writes += 1;
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            self.flushes += 1;
            Ok(())
        }
    }
    let messages: Vec<_> = (0..32).map(|id| json!({"id":id,"method":"Метод"})).collect();
    let mut writer = Writer::default();
    wire::write_frames(&mut writer, &messages).unwrap();
    assert_eq!((writer.writes, writer.flushes), (1, 1));
    let mut reader = Cursor::new(writer.bytes);
    for expected in messages {
        assert_eq!(wire::read_frame(&mut reader).unwrap(), expected);
    }
    assert_eq!(reader.position(), reader.get_ref().len() as u64);
}
