//! Fixture queue and shard helpers with unit tests that run without BSL LS.
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) fn fixture_jobs(value: Option<&OsStr>) -> Result<usize, String> {
    let Some(value) = value else {
        return Ok(2);
    };
    value
        .to_str()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|jobs| (1..=8).contains(jobs))
        .ok_or_else(|| format!("BSLA_FIXTURE_JOBS must be an integer from 1 to 8, got {value:?}"))
}

// BSLA_FIXTURE_SHARD=k/n selects shard k of n (1 <= k <= n <= 64). The default 1/1 runs all fixtures.
// Use unsigned decimal integers without leading zeros.
pub(crate) fn fixture_shard(value: Option<&OsStr>) -> Result<(usize, usize), String> {
    let Some(value) = value else {
        return Ok((1, 1));
    };
    let invalid =
        || format!("BSLA_FIXTURE_SHARD must be k/n with n from 1 to 64 and k from 1 to n, got {value:?}");
    let number = |text: &str| {
        let plain = !text.starts_with('0') && text.bytes().all(|byte| byte.is_ascii_digit());
        plain.then(|| text.parse::<usize>().ok()).flatten()
    };
    let (index, total) = value
        .to_str()
        .and_then(|text| text.split_once('/'))
        .ok_or_else(invalid)?;
    match (number(index), number(total)) {
        (Some(index), Some(total)) if total <= 64 && index <= total => Ok((index, total)),
        _ => Err(invalid()),
    }
}

// Assign sorted names round-robin. Shard k takes zero-based indices congruent to k-1 modulo n. Each
// fixture runs once and shard sizes differ by at most one.
pub(crate) fn shard_cases<T: Clone>(cases: &[T], (index, total): (usize, usize)) -> Vec<T> {
    cases
        .iter()
        .enumerate()
        .filter(|(position, _)| position % total == index - 1)
        .map(|(_, case)| case.clone())
        .collect()
}

// BSLA_FIXTURE_FAIL_FAST=1 stops at the first mismatch. Only 0 and 1 are valid. The default runs the
// entire queue.
pub(crate) fn fixture_fail_fast(value: Option<&OsStr>) -> Result<bool, String> {
    match value.map(|value| value.to_str()) {
        None | Some(Some("0")) => Ok(false),
        Some(Some("1")) => Ok(true),
        Some(_) => Err(format!(
            "BSLA_FIXTURE_FAIL_FAST must be 0 or 1, got {:?}",
            value.unwrap_or_default()
        )),
    }
}

// Keep discovery order so the same selection always produces the same shards.
pub(crate) fn fixture_only(
    value: Option<&OsStr>,
    cases: &[(String, PathBuf)],
) -> Result<Vec<(String, PathBuf)>, String> {
    let Some(value) = value else {
        return Ok(cases.to_vec());
    };
    let names = value
        .to_str()
        .ok_or_else(|| format!("BSLA_FIXTURE_ONLY must be valid UTF-8, got {value:?}"))?;
    let mut directories = BTreeSet::new();
    for name in names.split(',') {
        if name.is_empty() {
            return Err(format!("BSLA_FIXTURE_ONLY: empty directory name in {value:?}"));
        }
        let prefix = format!("{name}/");
        if !cases.iter().any(|(id, _)| id.starts_with(&prefix)) {
            return Err(format!(
                "BSLA_FIXTURE_ONLY: no expectations in directory {name:?} in {value:?}"
            ));
        }
        directories.insert(name);
    }
    Ok(cases
        .iter()
        .filter(|(id, _)| {
            id.split_once('/')
                .is_some_and(|(name, _)| directories.contains(name))
        })
        .cloned()
        .collect())
}

// Run expectations from BSLA_FIXTURE_FIRST first so a failure elsewhere cannot hide their results.
// Preserve the order of the remaining entries.
pub(crate) fn fixture_first(
    value: Option<&OsStr>,
    cases: &[(String, PathBuf)],
) -> Result<Vec<(String, PathBuf)>, String> {
    let Some(value) = value else {
        return Ok(cases.to_vec());
    };
    let prefix = format!("{}/", value.to_string_lossy());
    let (first, rest): (Vec<_>, Vec<_>) = cases.iter().cloned().partition(|(id, _)| id.starts_with(&prefix));
    if first.is_empty() {
        return Err(format!(
            "BSLA_FIXTURE_FIRST: no expectations in directory {value:?}"
        ));
    }
    Ok(first.into_iter().chain(rest).collect())
}

// Take each entry once and return results in index order. When stop returns true, finish and include
// work already in progress without taking more entries.
pub(crate) fn parallel_cases_until<T: Sync, R: Send>(
    cases: &[T],
    jobs: usize,
    stop: impl Fn(&R) -> bool + Sync,
    run: impl Fn(&T) -> R + Sync,
) -> Vec<(usize, R)> {
    let queue = Mutex::new(cases.iter().enumerate());
    let stopped = AtomicBool::new(false);
    let mut results = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..jobs)
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    loop {
                        // Read the stop flag under the same queue lock that protects the stop decision.
                        let next = {
                            let mut queue = queue.lock().unwrap();
                            if stopped.load(Ordering::SeqCst) {
                                None
                            } else {
                                queue.next()
                            }
                        };
                        let Some((index, case)) = next else {
                            break;
                        };
                        let result = run(case);
                        // Decide under the queue lock so every subsequent worker sees the flag.
                        {
                            let _queue = queue.lock().unwrap();
                            if stop(&result) {
                                stopped.store(true, Ordering::SeqCst);
                            }
                        }
                        results.push((index, result));
                    }
                    results
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    results.sort_by_key(|(index, _)| *index);
    results
}

pub(crate) fn parallel_cases<T: Sync, R: Send>(
    cases: &[T],
    jobs: usize,
    run: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    parallel_cases_until(cases, jobs, |_| false, run)
        .into_iter()
        .map(|(_, result)| result)
        .collect()
}

#[test]
fn fixture_job_count_defaults_to_two_and_rejects_values_outside_one_to_eight() {
    assert_eq!(fixture_jobs(None), Ok(2));
    for jobs in 1..=8 {
        assert_eq!(fixture_jobs(Some(OsStr::new(&jobs.to_string()))), Ok(jobs));
    }
    for value in ["", "0", "9", "-1", "2.5", "два", " 2"] {
        assert_eq!(
            fixture_jobs(Some(OsStr::new(value))),
            Err(format!(
                "BSLA_FIXTURE_JOBS must be an integer from 1 to 8, got {value:?}"
            ))
        );
    }
}

#[test]
fn fixture_shard_defaults_to_all_cases_and_rejects_malformed_values() {
    assert_eq!(fixture_shard(None), Ok((1, 1)));
    for (value, shard) in [
        ("1/1", (1, 1)),
        ("2/3", (2, 3)),
        ("6/6", (6, 6)),
        ("64/64", (64, 64)),
        ("1/64", (1, 64)),
    ] {
        assert_eq!(fixture_shard(Some(OsStr::new(value))), Ok(shard), "{value}");
    }
    for value in [
        "",
        "1",
        "/",
        "0/4",
        "5/4",
        "x/y",
        "1/0",
        "1/65",
        "01/4",
        "1/04",
        "-1/4",
        "+1/4",
        "1/-4",
        "1.5/4",
        " 1/4",
        "1/4 ",
        "1/2/3",
        "1\\4",
        "99999999999999999999/99999999999999999999",
    ] {
        assert_eq!(
            fixture_shard(Some(OsStr::new(value))),
            Err(format!(
                "BSLA_FIXTURE_SHARD must be k/n with n from 1 to 64 and k from 1 to n, got {value:?}"
            )),
            "{value:?}"
        );
    }
}

#[test]
fn fixture_shards_give_each_case_to_exactly_one_share_in_round_robin_order() {
    for count in [0, 1, 5, 22, 23, 47] {
        let cases: Vec<String> = (0..count)
            .map(|position| format!("fixture-{position:02}"))
            .collect();
        for total in 1..=6 {
            let shares: Vec<Vec<String>> = (1..=total)
                .map(|index| shard_cases(&cases, (index, total)))
                .collect();
            let mut joined: Vec<String> = shares.iter().flatten().cloned().collect();
            joined.sort();
            assert_eq!(
                joined, cases,
                "{count} fixtures, {total} shards: each fixture exactly once"
            );
            let largest = shares.iter().map(Vec::len).max().unwrap();
            let smallest = shares.iter().map(Vec::len).min().unwrap();
            assert!(
                largest - smallest <= 1,
                "{count} fixtures, {total} shards: sizes {shares:?}"
            );
            for (index, share) in shares.iter().enumerate() {
                let expected: Vec<String> = cases.iter().skip(index).step_by(total).cloned().collect();
                assert_eq!(share, &expected, "{count} fixtures, shard {}/{total}", index + 1);
            }
        }
    }
    // Distribute five entries across three shards round-robin.
    let cases = ["a", "b", "c", "d", "e"];
    assert_eq!(shard_cases(&cases, (1, 3)), ["a", "d"]);
    assert_eq!(shard_cases(&cases, (2, 3)), ["b", "e"]);
    assert_eq!(shard_cases(&cases, (3, 3)), ["c"]);
    assert_eq!(shard_cases(&cases, (1, 1)), cases);
}

#[test]
fn fixture_queue_processes_each_case_once_and_keeps_result_order() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let cases: Vec<_> = (0..17).collect();
    for jobs in [1, 2, 8] {
        let counts: Vec<_> = cases.iter().map(|_| AtomicUsize::new(0)).collect();
        let results = parallel_cases(&cases, jobs, |&case| {
            counts[case].fetch_add(1, Ordering::SeqCst);
            case * case
        });
        assert_eq!(results, (0..17).map(|case| case * case).collect::<Vec<_>>());
        assert_eq!(
            counts
                .iter()
                .map(|count| count.load(Ordering::SeqCst))
                .collect::<Vec<_>>(),
            vec![1; 17]
        );
        assert_eq!(
            parallel_cases::<usize, usize>(&[], jobs, |&case| case),
            Vec::<usize>::new()
        );
    }
}

#[test]
fn fixture_fail_fast_accepts_only_zero_and_one() {
    assert_eq!(fixture_fail_fast(None), Ok(false));
    assert_eq!(fixture_fail_fast(Some(OsStr::new("0"))), Ok(false));
    assert_eq!(fixture_fail_fast(Some(OsStr::new("1"))), Ok(true));
    for value in ["", "2", "true", " 1", "01", "-1"] {
        assert_eq!(
            fixture_fail_fast(Some(OsStr::new(value))),
            Err(format!("BSLA_FIXTURE_FAIL_FAST must be 0 or 1, got {value:?}")),
            "{value:?}"
        );
    }
}

#[test]
fn fixture_queue_stops_taking_new_cases_after_the_first_discrepancy_and_finishes_started_ones() {
    use std::sync::atomic::AtomicUsize;

    let cases: Vec<usize> = (0..40).collect();
    // One worker preserves queue order. Nothing runs after the mismatch at index 5.
    let started = AtomicUsize::new(0);
    let results = parallel_cases_until(
        &cases,
        1,
        |&result| result == 5,
        |&case| {
            started.fetch_add(1, Ordering::SeqCst);
            case
        },
    );
    assert_eq!(results, (0..=5).map(|case| (case, case)).collect::<Vec<_>>());
    assert_eq!(started.load(Ordering::SeqCst), 6);
    // Hold results from index 6 onward until the stop decision. Count all jobs already running, at most
    // jobs - 1 extra, and start no more.
    for jobs in [2, 4, 8] {
        let started = AtomicUsize::new(0);
        let decided = AtomicBool::new(false);
        let results = parallel_cases_until(
            &cases,
            jobs,
            |&result| {
                let discrepancy = result == 5;
                if discrepancy {
                    decided.store(true, Ordering::SeqCst);
                }
                discrepancy
            },
            |&case| {
                started.fetch_add(1, Ordering::SeqCst);
                while case > 5 && !decided.load(Ordering::SeqCst) {
                    std::thread::yield_now();
                }
                case
            },
        );
        let processed: Vec<usize> = results.iter().map(|(index, _)| *index).collect();
        assert_eq!(
            processed,
            (0..processed.len()).collect::<Vec<_>>(),
            "{jobs}: take consecutive entries from the front of the queue"
        );
        assert!(processed.contains(&5), "{jobs}: results include the mismatch");
        assert!(
            processed.len() <= 6 + (jobs - 1),
            "{jobs}: processed {}",
            processed.len()
        );
        assert_eq!(
            started.load(Ordering::SeqCst),
            processed.len(),
            "{jobs}: results include every started job"
        );
    }
    // Run all entries when none fail. An empty queue returns no results.
    let all = parallel_cases_until(&cases, 3, |_: &usize| false, |&case| case);
    assert_eq!(all, cases.iter().map(|&case| (case, case)).collect::<Vec<_>>());
    assert_eq!(
        parallel_cases_until(&[] as &[usize], 3, |_: &usize| true, |&case| case),
        Vec::<(usize, usize)>::new()
    );
}

#[test]
fn fixture_only_keeps_all_expectations_from_exact_directory_names() {
    let case = |id: &str| (id.to_owned(), PathBuf::from(id));
    let cases = [
        case("a/expected.json"),
        case("a-more/expected.json"),
        case("b/expected-block.json"),
        case("b/expected.json"),
    ];
    assert_eq!(fixture_only(None, &cases), Ok(cases.to_vec()));
    assert_eq!(
        fixture_only(Some(OsStr::new("b,a")), &cases),
        Ok(vec![cases[0].clone(), cases[2].clone(), cases[3].clone()])
    );
    assert_eq!(
        fixture_only(Some(OsStr::new("a")), &cases),
        Ok(vec![cases[0].clone()])
    );
}

#[test]
fn fixture_only_rejects_unknown_directories_and_empty_items() {
    let cases = [("a-more/expected.json".to_owned(), PathBuf::new())];
    for value in ["a", "a-more,missing", "", ",a-more", "a-more,", "a-more,,a-more"] {
        let error = fixture_only(Some(OsStr::new(value)), &cases).unwrap_err();
        assert!(error.contains("BSLA_FIXTURE_ONLY"), "{error}");
        assert!(error.contains(&format!("{value:?}")), "{error}");
    }
}

#[test]
fn fixture_first_moves_one_directory_to_the_front_and_keeps_the_rest_in_order() {
    let case = |id: &str| (id.to_owned(), PathBuf::from(id));
    let cases = [
        case("a/expected.json"),
        case("b/expected.json"),
        case("b/expected-2.json"),
        case("c/expected.json"),
    ];
    assert_eq!(fixture_first(None, &cases), Ok(cases.to_vec()));
    assert_eq!(
        fixture_first(Some(OsStr::new("c")), &cases),
        Ok(vec![
            cases[3].clone(),
            cases[0].clone(),
            cases[1].clone(),
            cases[2].clone()
        ])
    );
    assert_eq!(
        fixture_first(Some(OsStr::new("b")), &cases),
        Ok(vec![
            cases[1].clone(),
            cases[2].clone(),
            cases[0].clone(),
            cases[3].clone()
        ])
    );
    // Require the full directory name. Reject prefix matches and explain unknown names.
    assert_eq!(
        fixture_first(Some(OsStr::new("")), &cases),
        Err("BSLA_FIXTURE_FIRST: no expectations in directory \"\"".to_owned())
    );
    assert_eq!(
        fixture_first(Some(OsStr::new("x")), &cases),
        Err("BSLA_FIXTURE_FIRST: no expectations in directory \"x\"".to_owned())
    );
}

#[test]
fn fixture_queue_starts_next_case_while_another_worker_is_busy() {
    use std::{sync::mpsc, time::Duration};

    let (finished, waiting) = mpsc::channel();
    let waiting = Mutex::new(waiting);
    let results = parallel_cases(&[0, 1, 2], 2, |&case| match case {
        0 => waiting
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .is_ok(),
        2 => finished.send(()).is_ok(),
        _ => true,
    });
    // The first job waits for the third. Waiting for both jobs before starting the next would deadlock.
    assert_eq!(results, vec![true, true, true]);
}
