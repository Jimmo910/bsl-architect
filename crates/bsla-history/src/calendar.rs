//! Calculate the UTC calendar window independently of the local clock and time zone.
use anyhow::{Result, ensure};

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m, d)
}

fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + day - 1 - 719468
}

pub(crate) fn date(timestamp: i64) -> String {
    let (y, m, d) = civil(timestamp.div_euclid(86400));
    format!("{y:04}-{m:02}-{d:02}")
}

pub(crate) fn since(timestamp: i64, months: u32) -> Result<i64> {
    // Keep arithmetic safe and years within four digits.
    ensure!(
        (-62135596800..=253402300799).contains(&timestamp),
        "Commit date outside the year range 0001-9999"
    );
    let (y, m, d) = civil(timestamp.div_euclid(86400));
    let target = y * 12 + m - 1 - i64::from(months);
    let year = target.div_euclid(12);
    let month = target.rem_euclid(12) + 1;
    ensure!(
        (1..=9999).contains(&year),
        "History window extends outside the year range 0001-9999"
    );
    let next = if month == 12 {
        days(year + 1, 1, 1)
    } else {
        days(year, month + 1, 1)
    };
    let last_day = next - days(year, month, 1);
    Ok(days(year, month, d.min(last_day)) * 86400 + timestamp.rem_euclid(86400))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn calendar_clamps_leap_day_and_preserves_time() {
        let leap = days(2024, 2, 29) * 86400 + 43210;
        assert_eq!(since(leap, 12).unwrap(), days(2023, 2, 28) * 86400 + 43210);
        assert_eq!(date(since(days(2024, 3, 31) * 86400, 1).unwrap()), "2024-02-29");
        assert_eq!(date(since(days(2026, 1, 31) * 86400, 2).unwrap()), "2025-11-30");
        assert_eq!(since(leap, 0).unwrap(), leap);
        assert!(since(leap, u32::MAX).is_err());
        assert!(since(i64::MAX, 1).is_err());
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(-1), "1969-12-31");
    }
}
