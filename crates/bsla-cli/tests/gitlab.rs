#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bsla_cli::gitlab::{COMMENT_MARKER, GitLab, NoteAction, TokenKind};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const TOKEN: &str = "test-secret-not-for-logs";
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
const SERVER_WAIT: Duration = Duration::from_secs(60);
const EXPECTED_TIMEOUT: Duration = Duration::from_secs(5);

struct Reply {
    status: u16,
    body: String,
    next: Option<String>,
    hold_headers: Option<Receiver<()>>,
    hold_body: Option<Receiver<()>>,
    location: Option<String>,
    chunk_size: usize,
    chunk_pause: Duration,
    truncate_at: Option<usize>,
    allow_disconnect: bool,
}

impl Reply {
    fn json(status: u16, body: &str) -> Self {
        Self {
            status,
            body: body.into(),
            next: None,
            hold_headers: None,
            hold_body: None,
            location: None,
            chunk_size: usize::MAX,
            chunk_pause: Duration::ZERO,
            truncate_at: None,
            allow_disconnect: false,
        }
    }
    fn next(mut self, page: &str) -> Self {
        self.next = Some(page.into());
        self
    }
    fn location(mut self, url: &str) -> Self {
        self.location = Some(url.into());
        self
    }
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}
impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

struct Server {
    url: String,
    requests: JoinHandle<Vec<Request>>,
}
impl Server {
    fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/api/v4", listener.local_addr().unwrap());
        let requests = thread::spawn(move || {
            let mut requests = Vec::new();
            for reply in replies {
                let deadline = Instant::now() + SERVER_WAIT;
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                Instant::now() < deadline,
                                "Client did not send the expected request"
                            );
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(error) => panic!("Test server error: {error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(SERVER_WAIT)).unwrap();
                stream.set_write_timeout(Some(SERVER_WAIT)).unwrap();
                requests.push(read_request(&mut stream));
                if let Some(release) = reply.hold_headers {
                    release.recv_timeout(SERVER_WAIT).unwrap();
                }
                let mut response = format!(
                    "HTTP/1.1 {} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                    reply.status,
                    reply.body.len()
                );
                if let Some(next) = reply.next {
                    response.push_str(&format!("X-Next-Page: {next}\r\n"));
                }
                if let Some(location) = reply.location {
                    response.push_str(&format!("Location: {location}\r\n"));
                }
                response.push_str("\r\n");
                let send = (|| -> std::io::Result<()> {
                    stream.write_all(response.as_bytes())?;
                    let bytes = reply.body.as_bytes();
                    let bytes = &bytes[..reply.truncate_at.unwrap_or(bytes.len())];
                    for (index, chunk) in bytes.chunks(reply.chunk_size).enumerate() {
                        if index > 0 {
                            if let Some(release) = &reply.hold_body {
                                release.recv_timeout(SERVER_WAIT).unwrap();
                            } else {
                                thread::sleep(reply.chunk_pause);
                            }
                        }
                        stream.write_all(chunk)?;
                    }
                    Ok(())
                })();
                // Allow send failures only when the test expects a timeout.
                if !reply.allow_disconnect {
                    send.unwrap();
                }
            }
            requests
        });
        Self { url, requests }
    }
    fn finish(self) -> Vec<Request> {
        self.requests.join().unwrap()
    }
}

fn read_request(stream: &mut TcpStream) -> Request {
    let mut bytes = Vec::new();
    let boundary = loop {
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        bytes.push(byte[0]);
        if bytes.ends_with(b"\r\n\r\n") {
            break bytes.len();
        }
        assert!(bytes.len() < 64 * 1024, "Request header too large");
    };
    let header = std::str::from_utf8(&bytes).unwrap();
    let mut lines = header.split("\r\n");
    let mut first = lines.next().unwrap().split(' ');
    let method = first.next().unwrap().to_string();
    let path = first.next().unwrap().to_string();
    let headers: Vec<_> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_string(), value.trim().to_string()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("Content-Length"))
        .map(|(_, value)| value.parse().unwrap())
        .unwrap_or(0);
    bytes.resize(boundary + length, 0);
    stream.read_exact(&mut bytes[boundary..]).unwrap();
    Request {
        method,
        path,
        headers,
        body: String::from_utf8(bytes[boundary..].to_vec()).unwrap(),
    }
}

fn client(server: &Server, kind: TokenKind) -> GitLab {
    GitLab::with_token(
        &server.url,
        "группа/проект с пробелом",
        42,
        TOKEN.into(),
        kind,
        HTTP_TIMEOUT,
    )
    .unwrap()
}

fn body(version: u8) -> String {
    format!("{COMMENT_MARKER}\nОтчёт {version}\nСтрока с \"кавычками\"")
}

#[test]
fn creates_then_updates_own_note_without_touching_other_notes() {
    let others = serde_json::json!([{ "id": 11, "body": "Чужой комментарий" }, { "id": 12, "body": format!("Текст перед {COMMENT_MARKER}") }]);
    let with_own = serde_json::json!([{ "id": 11, "body": "Чужой комментарий" }, { "id": 20, "body": "<!-- bsl-architect:report -->\nРанее опубликованный отчёт" }]);
    let server = Server::start(vec![
        Reply::json(200, &others.to_string()),
        Reply::json(201, "{\"id\":20}"),
        Reply::json(200, &with_own.to_string()),
        Reply::json(200, &with_own.to_string()),
        Reply::json(200, "{}"),
    ]);
    let client = client(&server, TokenKind::Private);
    assert_eq!(client.upsert(&body(1)).unwrap(), NoteAction::Created(20));
    assert_eq!(client.upsert(&body(2)).unwrap(), NoteAction::Updated(20));
    let requests = server.finish();
    assert_eq!(
        requests
            .iter()
            .map(|request| request.method.as_str())
            .collect::<Vec<_>>(),
        ["GET", "POST", "GET", "GET", "PUT"]
    );
    let path = "/api/v4/projects/%D0%B3%D1%80%D1%83%D0%BF%D0%BF%D0%B0%2F%D0%BF%D1%80%D0%BE%D0%B5%D0%BA%D1%82%20%D1%81%20%D0%BF%D1%80%D0%BE%D0%B1%D0%B5%D0%BB%D0%BE%D0%BC/merge_requests/42/notes";
    assert_eq!(requests[0].path, format!("{path}?per_page=100&page=1"));
    assert_eq!(requests[1].path, path);
    assert_eq!(requests[4].path, format!("{path}/20"));
    for request in &requests {
        assert!(request.header("PRIVATE-TOKEN") == Some(TOKEN));
        assert_eq!(request.header("JOB-TOKEN"), None);
    }
    for (index, version) in [(1, 1), (4, 2)] {
        assert_eq!(requests[index].header("Content-Type"), Some("application/json"));
        let payload: serde_json::Value = serde_json::from_str(&requests[index].body).unwrap();
        assert_eq!(payload, serde_json::json!({ "body": body(version) }));
    }
}

#[test]
fn finds_own_note_on_second_page_and_uses_job_header() {
    let own = serde_json::json!([{ "id": 99, "body": body(1) }]);
    let server = Server::start(vec![
        Reply::json(200, "[{\"id\":2,\"body\":\"Чужая\"}]").next("2"),
        Reply::json(200, &own.to_string()).next(""),
        Reply::json(200, "{}"),
    ]);
    assert_eq!(
        client(&server, TokenKind::Job).upsert(&body(2)).unwrap(),
        NoteAction::Updated(99)
    );
    let requests = server.finish();
    assert_eq!(
        requests
            .iter()
            .map(|request| request.method.as_str())
            .collect::<Vec<_>>(),
        ["GET", "GET", "PUT"]
    );
    assert!(requests[1].path.ends_with("?per_page=100&page=2"));
    assert!(requests[2].path.ends_with("/notes/99"));
    for request in &requests {
        assert!(request.header("JOB-TOKEN") == Some(TOKEN));
        assert_eq!(request.header("PRIVATE-TOKEN"), None);
    }
}

#[test]
fn creates_after_last_empty_page() {
    let server = Server::start(vec![
        Reply::json(200, "[]").next("2"),
        Reply::json(200, "[]").next(""),
        Reply::json(201, "{\"id\":55}"),
        Reply::json(200, "[{\"id\":55,\"body\":\"<!-- bsl-architect:report -->\"}]"),
    ]);
    assert_eq!(
        client(&server, TokenKind::Private).upsert(&body(1)).unwrap(),
        NoteAction::Created(55)
    );
    assert_eq!(
        server
            .finish()
            .iter()
            .map(|request| request.method.as_str())
            .collect::<Vec<_>>(),
        ["GET", "GET", "POST", "GET"]
    );
}

#[test]
fn status_errors_include_code_but_never_reflected_token() {
    for status in [401, 500] {
        for operation in ["GET", "POST", "PUT"] {
            let mut replies = Vec::new();
            if operation != "GET" {
                let notes = if operation == "PUT" {
                    serde_json::json!([{ "id": 7, "body": body(1) }]).to_string()
                } else {
                    "[]".into()
                };
                replies.push(Reply::json(200, &notes));
            }
            replies.push(Reply::json(status, TOKEN));
            let server = Server::start(replies);
            let error = client(&server, TokenKind::Private).upsert(&body(1)).unwrap_err();
            let text = format!("{error:?} {error:#}");
            assert!(text.contains(&format!("HTTP {status}")));
            assert!(!text.contains(TOKEN));
            let requests = server.finish();
            assert_eq!(requests.last().unwrap().method, operation);
        }
    }
}

#[test]
fn malformed_json_and_pagination_do_not_leak_response() {
    for reply in [
        Reply::json(200, TOKEN),
        Reply::json(200, "[]").next("1"),
        Reply::json(200, "[]").next(TOKEN),
    ] {
        let server = Server::start(vec![reply]);
        let error = client(&server, TokenKind::Private).upsert(&body(1)).unwrap_err();
        let text = format!("{error:#}");
        assert!(text.contains("GitLab HTTP 200"));
        assert!(!text.contains(TOKEN));
        assert_eq!(server.finish().len(), 1);
    }
}

#[test]
fn network_failure_and_timeout_are_clear_and_secret_free() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let client =
        GitLab::with_token(&url, "project", 1, TOKEN.into(), TokenKind::Private, HTTP_TIMEOUT).unwrap();
    let error = client.upsert(&body(1)).unwrap_err();
    let message = format!("{error:#}");
    assert!(
        message.contains("network or TLS error") || message.contains("timed out"),
        "{message}"
    );
    assert!(!message.contains(TOKEN));
    assert!(!format!("{error:?}").contains(TOKEN));
    // Hold the response until the client returns so scheduling cannot change the event order.
    let (release, gate) = mpsc::channel();
    let mut reply = Reply::json(200, "[]");
    reply.hold_headers = Some(gate);
    reply.allow_disconnect = true;
    let server = Server::start(vec![reply]);
    let client = GitLab::with_token(
        &server.url,
        "project",
        1,
        TOKEN.into(),
        TokenKind::Private,
        EXPECTED_TIMEOUT,
    )
    .unwrap();
    let result = client.upsert(&body(1));
    release.send(()).unwrap();
    let error = result.unwrap_err();
    let message = format!("{error:#}");
    assert!(message.contains("timed out"), "{message}");
    assert!(!message.contains(TOKEN));
    assert!(!format!("{error:?}").contains(TOKEN));
    assert_eq!(server.finish().len(), 1);
}

#[test]
fn redirects_are_rejected_with_status() {
    let redirected = TcpListener::bind("127.0.0.1:0").unwrap();
    redirected.set_nonblocking(true).unwrap();
    let location = format!("http://{}/redirected", redirected.local_addr().unwrap());
    let server = Server::start(vec![Reply::json(302, TOKEN).location(&location)]);
    let error = client(&server, TokenKind::Private).upsert(&body(1)).unwrap_err();
    assert_eq!(error.to_string(), "GitLab HTTP 302: server rejected the request");
    assert_eq!(server.finish().len(), 1);
    assert_eq!(
        redirected.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
fn validates_options_and_requires_marker() {
    let missing = GitLab::from_env(
        "http://localhost",
        "project",
        1,
        "BSLA_MISSING_TOKEN_88C13D566A",
        TokenKind::Private,
    );
    assert_eq!(
        missing.err().unwrap().to_string(),
        "GitLab token environment variable is unset or contains invalid UTF-8"
    );
    for api in [
        "не URL",
        "file:///tmp/token",
        "https://user:pass@example.invalid",
        "https://example.invalid?token=secret",
    ] {
        let error = GitLab::with_token(
            api,
            "project",
            1,
            TOKEN.into(),
            TokenKind::Private,
            Duration::from_secs(1),
        )
        .err()
        .unwrap();
        assert_eq!(error.to_string(), "Invalid GitLab API URL");
    }
    let client = GitLab::with_token(
        "http://localhost",
        "project",
        1,
        TOKEN.into(),
        TokenKind::Private,
        Duration::from_secs(1),
    )
    .unwrap();
    assert_eq!(
        client.upsert("Нет метки").unwrap_err().to_string(),
        "Comment does not start with the analyzer marker"
    );
    for token in ["", "bad\r\nheader", "bad token", "секрет"] {
        assert_eq!(
            GitLab::with_token(
                "http://localhost",
                "project",
                1,
                token.into(),
                TokenKind::Private,
                Duration::from_secs(1)
            )
            .err()
            .unwrap()
            .to_string(),
            "Invalid GitLab token"
        );
    }
}

#[test]
fn environment_token_is_used_without_mutating_test_process_environment() {
    if let Ok(api) = std::env::var("BSLA_TEST_GITLAB_API") {
        let client =
            GitLab::from_env(&api, "project", 1, "BSLA_TEST_GITLAB_TOKEN", TokenKind::Private).unwrap();
        assert_eq!(client.upsert(&body(1)).unwrap(), NoteAction::Created(8));
        return;
    }
    let server = Server::start(vec![
        Reply::json(200, "[]"),
        Reply::json(201, "{\"id\":8}"),
        Reply::json(200, "[{\"id\":8,\"body\":\"<!-- bsl-architect:report -->\"}]"),
    ]);
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "environment_token_is_used_without_mutating_test_process_environment",
        ])
        .env("BSLA_TEST_GITLAB_API", &server.url)
        .env("BSLA_TEST_GITLAB_TOKEN", TOKEN)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let requests = server.finish();
    assert_eq!(requests.len(), 3);
    for request in requests {
        assert!(request.header("PRIVATE-TOKEN") == Some(TOKEN));
    }
}

#[test]
fn large_notes_page_is_streamed_and_updates_literal_contract_marker() {
    let large = "а".repeat(55 * 1024);
    let notes: Vec<_> = (1..=100).map(|id| serde_json::json!({
        "id": id,
        "body": if id == 1 { format!("<!-- bsl-architect:report -->\n{large}") } else { large.clone() },
    })).collect();
    let page = serde_json::to_string(&notes).unwrap();
    assert!(page.len() > 10 * 1024 * 1024);
    let server = Server::start(vec![Reply::json(200, &page), Reply::json(200, "{}")]);
    assert_eq!(
        client(&server, TokenKind::Private).upsert(&body(2)).unwrap(),
        NoteAction::Updated(1)
    );
    let requests = server.finish();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].method, "PUT");
    assert!(requests[1].path.ends_with("/notes/1"));
}

#[test]
fn existing_duplicates_across_pages_are_removed_but_other_notes_are_preserved() {
    let server = Server::start(vec![
        Reply::json(200, "[{\"id\":20,\"body\":\"<!-- bsl-architect:report -->\"}]").next("2"),
        Reply::json(
            200,
            "[{\"id\":10,\"body\":\"<!-- bsl-architect:report -->\"},{\"id\":5,\"body\":\"Чужой\"}]",
        )
        .next(""),
        Reply::json(200, "{}"),
        Reply::json(204, ""),
    ]);
    assert_eq!(
        client(&server, TokenKind::Private).upsert(&body(2)).unwrap(),
        NoteAction::Updated(10)
    );
    let requests = server.finish();
    assert_eq!(
        requests
            .iter()
            .map(|request| request.method.as_str())
            .collect::<Vec<_>>(),
        ["GET", "GET", "PUT", "DELETE"]
    );
    assert!(requests[2].path.ends_with("/notes/10"));
    assert!(requests[3].path.ends_with("/notes/20"));
}

#[test]
fn simultaneous_empty_reads_and_creations_leave_exactly_one_report() {
    use std::collections::BTreeMap;
    use std::sync::{
        Arc, Barrier, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/api/v4", listener.local_addr().unwrap());
    let notes = Arc::new(Mutex::new(BTreeMap::from([(
        7_u64,
        "Чужой комментарий".to_owned(),
    )])));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let worker_notes = Arc::clone(&notes);
    let worker_requests = Arc::clone(&requests);
    let worker_stop = Arc::clone(&stop);
    let server = thread::spawn(move || {
        let initial = Arc::new(Barrier::new(2));
        let created = Arc::new(Barrier::new(2));
        let reads = Arc::new(AtomicUsize::new(0));
        let next = Arc::new(AtomicUsize::new(100));
        let mut handlers = Vec::new();
        let deadline = Instant::now() + SERVER_WAIT;
        while !worker_stop.load(Ordering::SeqCst) {
            assert!(Instant::now() < deadline, "Clients did not finish publishing");
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let notes = Arc::clone(&worker_notes);
                    let requests = Arc::clone(&worker_requests);
                    let initial = Arc::clone(&initial);
                    let created = Arc::clone(&created);
                    let reads = Arc::clone(&reads);
                    let next = Arc::clone(&next);
                    handlers.push(thread::spawn(move || {
                        stream.set_nonblocking(false).unwrap();
                        stream.set_read_timeout(Some(SERVER_WAIT)).unwrap();
                        stream.set_write_timeout(Some(SERVER_WAIT)).unwrap();
                        let request = read_request(&mut stream);
                        let (status, response) = match request.method.as_str() {
                            "GET" if reads.fetch_add(1, Ordering::SeqCst) < 2 => {
                                // Both clients must receive an empty list before either sends a POST.
                                initial.wait();
                                (200, "[]".to_owned())
                            }
                            "GET" => {
                                let notes = notes.lock().unwrap();
                                let page: Vec<_> = notes.iter().map(|(id, body)| serde_json::json!({"id": id, "body": body})).collect();
                                (200, serde_json::to_string(&page).unwrap())
                            }
                            "POST" => {
                                let id = next.fetch_add(1, Ordering::SeqCst) as u64;
                                let payload: serde_json::Value = serde_json::from_str(&request.body).unwrap();
                                notes.lock().unwrap().insert(id, payload["body"].as_str().unwrap().into());
                                created.wait();
                                (201, format!("{{\"id\":{id}}}"))
                            }
                            "PUT" => {
                                let id = request.path.rsplit('/').next().unwrap().parse::<u64>().unwrap();
                                let payload: serde_json::Value = serde_json::from_str(&request.body).unwrap();
                                assert!(notes.lock().unwrap().contains_key(&id));
                                notes.lock().unwrap().insert(id, payload["body"].as_str().unwrap().into());
                                (200, "{}".into())
                            }
                            "DELETE" => {
                                let id = request.path.rsplit('/').next().unwrap().parse::<u64>().unwrap();
                                let removed = notes.lock().unwrap().remove(&id);
                                (if removed.is_some() { 204 } else { 404 }, String::new())
                            }
                            method => panic!("Unexpected method: {method}"),
                        };
                        requests.lock().unwrap().push(request);
                        write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
                    }));
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(1))
                }
                Err(error) => panic!("Server error: {error}"),
            }
        }
        for handler in handlers {
            handler.join().unwrap();
        }
    });
    let make_client =
        || GitLab::with_token(&url, "проект", 42, TOKEN.into(), TokenKind::Private, HTTP_TIMEOUT).unwrap();
    let first = make_client();
    let second = make_client();
    let results = thread::scope(|scope| {
        let a = scope.spawn(|| first.upsert(&body(1)));
        let b = scope.spawn(|| second.upsert(&body(2)));
        [a.join().unwrap(), b.join().unwrap()]
    });
    stop.store(true, Ordering::SeqCst);
    server.join().unwrap();
    let actions: Vec<_> = results.into_iter().map(Result::unwrap).collect();
    assert_eq!(
        actions
            .iter()
            .filter(|action| **action == NoteAction::Created(100))
            .count(),
        1
    );
    assert_eq!(
        actions
            .iter()
            .filter(|action| **action == NoteAction::Updated(100))
            .count(),
        1
    );
    let notes = notes.lock().unwrap();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes.get(&7).unwrap(), "Чужой комментарий");
    assert!(notes.get(&100).unwrap() == &body(1) || notes.get(&100).unwrap() == &body(2));
    let requests = requests.lock().unwrap();
    assert_eq!(
        requests.iter().filter(|request| request.method == "POST").count(),
        2
    );
    assert!(
        requests
            .iter()
            .filter(|request| request.method == "DELETE")
            .all(|request| request.path.ends_with("/101"))
    );
}

#[test]
fn slow_successful_headers_are_accepted_within_request_timeout() {
    let (release, gate) = mpsc::channel();
    let mut reply = Reply::json(200, "[{\"id\":23,\"body\":\"<!-- bsl-architect:report -->\"}]");
    reply.hold_headers = Some(gate);
    reply.allow_disconnect = true;
    let server = Server::start(vec![reply, Reply::json(200, "{}")]);
    let delayed = thread::spawn(move || {
        // Delay longer than two seconds but less than the configured timeout.
        thread::sleep(Duration::from_secs(3));
        release.send(()).unwrap();
    });
    let result = client(&server, TokenKind::Private).upsert(&body(2));
    delayed.join().unwrap();
    assert_eq!(result.unwrap(), NoteAction::Updated(23));
    let requests = server.finish();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].method, "PUT");
    assert!(requests[1].path.ends_with("/notes/23"));
}

#[test]
fn slow_notes_body_is_read_completely_before_updating() {
    let notes = serde_json::json!([{ "id": 23, "body": body(1) }]).to_string();
    let mut reply = Reply::json(200, &notes);
    // Split both JSON tokens and multibyte Cyrillic characters across chunks.
    reply.chunk_size = 7;
    reply.chunk_pause = Duration::from_millis(5);
    let server = Server::start(vec![reply, Reply::json(200, "{}")]);
    assert_eq!(
        client(&server, TokenKind::Private).upsert(&body(2)).unwrap(),
        NoteAction::Updated(23)
    );
    let requests = server.finish();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].method, "PUT");
    assert!(requests[1].path.ends_with("/notes/23"));
}

#[test]
fn truncated_notes_body_is_a_read_error_even_after_valid_json() {
    // The second transfer contains a valid JSON prefix but falls short of Content-Length. Neither
    // partial response permits POST or PUT.
    for (text, truncate_at) in [(format!("[{TOKEN}"), 1), ("[]   ".into(), 2)] {
        let mut reply = Reply::json(200, &text);
        reply.truncate_at = Some(truncate_at);
        let server = Server::start(vec![reply]);
        let error = client(&server, TokenKind::Private).upsert(&body(1)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "GitLab HTTP 200: could not read response body (connection lost or timed out)"
        );
        assert!(!format!("{error:?}").contains(TOKEN));
        assert_eq!(server.finish().len(), 1);
    }
}

#[test]
fn notes_body_timeout_is_a_read_error_without_partial_update() {
    let (release, gate) = mpsc::channel();
    let mut reply = Reply::json(200, "[]  ");
    reply.chunk_size = 2;
    // The server sent a valid JSON prefix but still owes bytes under Content-Length.
    reply.hold_body = Some(gate);
    reply.allow_disconnect = true;
    let server = Server::start(vec![reply]);
    let client = GitLab::with_token(
        &server.url,
        "project",
        1,
        TOKEN.into(),
        TokenKind::Private,
        EXPECTED_TIMEOUT,
    )
    .unwrap();
    let result = client.upsert(&body(1));
    release.send(()).unwrap();
    let error = result.unwrap_err();
    assert_eq!(
        error.to_string(),
        "GitLab HTTP 200: could not read response body (connection lost or timed out)"
    );
    assert_eq!(server.finish().len(), 1);
}
