//! Retry a busy executable using a simulated clock.
use super::super::*;
use super::support::TEST_WAIT;

/// Sleeping advances the clock without waiting.
struct FakeClock {
    base: Instant,
    offset: std::cell::Cell<Duration>,
}
impl FakeClock {
    fn new() -> Self {
        Self {
            base: Instant::now(),
            offset: std::cell::Cell::new(Duration::ZERO),
        }
    }
    fn now(&self) -> Instant {
        self.base + self.offset.get()
    }
    fn advance(&self, by: Duration) {
        self.offset.set(self.offset.get() + by);
    }
}

fn busy_error() -> std::io::Error {
    std::io::ErrorKind::ExecutableFileBusy.into()
}

#[test]
fn busy_executable_is_retried_for_the_whole_window_and_then_reported_busy() {
    let clock = FakeClock::new();
    let attempts = std::cell::Cell::new(0_u32);
    assert_eq!(SPAWN_RETRY_WINDOW, Duration::from_secs(2));
    assert_eq!(SPAWN_RETRY_PAUSE, Duration::from_millis(20));
    let error = retry_while_busy(
        || {
            attempts.set(attempts.get() + 1);
            Err::<(), _>(busy_error())
        },
        || clock.now(),
        |by| clock.advance(by),
        clock.now() + Duration::from_secs(30),
        SPAWN_RETRY_WINDOW,
    )
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::ExecutableFileBusy);
    // A 2000 ms window with 20 ms delays permits 101 attempts from 0 through 2000 ms.
    assert_eq!(attempts.get(), 101);
    assert_eq!(clock.offset.get(), Duration::from_secs(2));
}

#[test]
fn last_pause_is_cut_to_the_rest_of_the_window() {
    let clock = FakeClock::new();
    let attempts = std::cell::Cell::new(0_u32);
    let error = retry_while_busy(
        || {
            attempts.set(attempts.get() + 1);
            Err::<(), _>(busy_error())
        },
        || clock.now(),
        |by| clock.advance(by),
        clock.now() + Duration::from_secs(30),
        Duration::from_millis(50),
    )
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::ExecutableFileBusy);
    // Delays of 20, 20 and 10 ms give attempts at 0, 20, 40 and 50 ms.
    assert_eq!(attempts.get(), 4);
    assert_eq!(clock.offset.get(), Duration::from_millis(50));
}

#[test]
fn deadline_shorter_than_the_window_ends_with_timeout_not_busy() {
    let clock = FakeClock::new();
    let attempts = std::cell::Cell::new(0_u32);
    let error = retry_while_busy(
        || {
            attempts.set(attempts.get() + 1);
            Err::<(), _>(busy_error())
        },
        || clock.now(),
        |by| clock.advance(by),
        clock.now() + Duration::from_millis(100),
        SPAWN_RETRY_WINDOW,
    )
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    // Try at 0, 20, 40, 60 and 80 ms. The deadline expires at 100 ms.
    assert_eq!(attempts.get(), 5);
    assert_eq!(clock.offset.get(), Duration::from_millis(100));
}

#[test]
fn slow_attempt_that_crosses_the_deadline_reports_timeout_not_busy() {
    let clock = FakeClock::new();
    let attempts = std::cell::Cell::new(0_u32);
    let error = retry_while_busy(
        || {
            attempts.set(attempts.get() + 1);
            // The attempt takes 150 ms and crosses the 100 ms deadline.
            clock.advance(Duration::from_millis(150));
            Err::<(), _>(busy_error())
        },
        || clock.now(),
        |by| clock.advance(by),
        clock.now() + Duration::from_millis(100),
        SPAWN_RETRY_WINDOW,
    )
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(attempts.get(), 1);
}

#[test]
fn executable_released_during_the_window_is_started_after_the_pauses() {
    let clock = FakeClock::new();
    let attempts = std::cell::Cell::new(0_u32);
    let started = retry_while_busy(
        || {
            attempts.set(attempts.get() + 1);
            if attempts.get() < 4 {
                Err(busy_error())
            } else {
                Ok(attempts.get())
            }
        },
        || clock.now(),
        |by| clock.advance(by),
        clock.now() + Duration::from_secs(30),
        SPAWN_RETRY_WINDOW,
    );
    // After three failures and three 20 ms delays the fourth attempt succeeds.
    assert_eq!(started.unwrap(), 4);
    assert_eq!(clock.offset.get(), Duration::from_millis(60));
}

#[test]
fn error_other_than_busy_is_returned_at_once_and_expired_deadline_makes_no_attempt() {
    let clock = FakeClock::new();
    let attempts = std::cell::Cell::new(0_u32);
    let error = retry_while_busy(
        || {
            attempts.set(attempts.get() + 1);
            Err::<(), _>(std::io::ErrorKind::NotFound.into())
        },
        || clock.now(),
        |by| clock.advance(by),
        clock.now() + Duration::from_secs(30),
        SPAWN_RETRY_WINDOW,
    )
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    assert_eq!((attempts.get(), clock.offset.get()), (1, Duration::ZERO));
    let error = retry_while_busy(
        || {
            attempts.set(attempts.get() + 1);
            Ok(())
        },
        || clock.now(),
        |by| clock.advance(by),
        clock.now(),
        SPAWN_RETRY_WINDOW,
    )
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(attempts.get(), 1);
}

#[test]
fn expired_deadline_prevents_spawning_even_a_free_executable() {
    let error = spawn_when_executable_is_free(&mut Command::new("/bin/true"), Instant::now()).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
}

/// Simulate a busy executable on every attempt, counting retries and advancing the clock on sleep.
fn busy_forever_through_the_wrapper(clock: &FakeClock, deadline: Instant) -> (std::io::Error, u32) {
    let attempts = std::cell::Cell::new(0_u32);
    let error = spawn_retrying(
        || {
            attempts.set(attempts.get() + 1);
            Err::<(), _>(busy_error())
        },
        || clock.now(),
        |by| clock.advance(by),
        deadline,
    )
    .unwrap_err();
    (error, attempts.get())
}

#[test]
fn wrapper_gives_a_busy_executable_a_two_second_window_with_twenty_millisecond_pauses() {
    let clock = FakeClock::new();
    // The launch deadline is much later, so the retry window supplied by the wrapper determines the
    // result.
    let (error, attempts) = busy_forever_through_the_wrapper(&clock, clock.now() + Duration::from_secs(30));
    assert_eq!(error.kind(), std::io::ErrorKind::ExecutableFileBusy);
    // A two-second window with 20 ms delays permits attempts from 0 through 2000 ms.
    assert_eq!(attempts, 2000 / 20 + 1);
    assert_eq!(clock.offset.get(), Duration::from_secs(2));
}

#[test]
fn wrapper_passes_the_launch_deadline_so_a_shorter_deadline_ends_with_timeout() {
    let clock = FakeClock::new();
    let (error, attempts) =
        busy_forever_through_the_wrapper(&clock, clock.now() + Duration::from_millis(100));
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    // Try at 0, 20, 40, 60 and 80 ms. The deadline expires at 100 ms.
    assert_eq!(attempts, 5);
    assert_eq!(clock.offset.get(), Duration::from_millis(100));
}

#[test]
fn real_wrapper_starts_a_free_executable_with_the_real_clock() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "exit 0"]);
    let mut child = spawn_when_executable_is_free(&mut command, Instant::now() + TEST_WAIT).unwrap();
    assert!(child.wait().unwrap().success());
}
