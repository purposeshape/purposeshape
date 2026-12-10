//! The provider's wall clock: the current UTC instant as RFC 3339 with
//! seconds precision (`YYYY-MM-DDTHH:MM:SSZ`), from std alone.

use std::time::{SystemTime, SystemTimeError, UNIX_EPOCH};

/// The current instant; an error when the system clock reads before 1970,
/// which no RFC 3339 stamp of this form can name.
pub fn utc_now_rfc3339() -> Result<String, SystemTimeError> {
    utc_rfc3339(SystemTime::now())
}

fn utc_rfc3339(instant: SystemTime) -> Result<String, SystemTimeError> {
    let since_epoch = instant.duration_since(UNIX_EPOCH)?;
    Ok(rfc3339_from_unix_seconds(since_epoch.as_secs()))
}

fn rfc3339_from_unix_seconds(seconds: u64) -> String {
    const SECONDS_PER_DAY: u64 = 86_400;
    let (year, month, day) = civil_from_days(seconds / SECONDS_PER_DAY);
    let time_of_day = seconds % SECONDS_PER_DAY;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time_of_day / 3600,
        time_of_day % 3600 / 60,
        time_of_day % 60
    )
}

/// The proleptic Gregorian date `days` after 1970-01-01, by Howard
/// Hinnant's `civil_from_days` over 400-year eras starting on 0000-03-01.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    const DAYS_PER_ERA: u64 = 146_097;
    let since_0000_03_01 = days + 719_468;
    let era = since_0000_03_01 / DAYS_PER_ERA;
    let day_of_era = since_0000_03_01 % DAYS_PER_ERA;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_based_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_based_month + 2) / 5 + 1;
    let month = if march_based_month < 10 {
        march_based_month + 3
    } else {
        march_based_month - 9
    };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_instants_format_as_rfc3339_utc() {
        for (seconds, expected) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_796_389_679, "2026-12-04T13:07:59Z"),
        ] {
            assert_eq!(rfc3339_from_unix_seconds(seconds), expected, "{seconds}");
        }
    }

    #[test]
    fn the_clock_reads_a_well_formed_instant() {
        let now = utc_now_rfc3339().expect("the host clock reads after 1970");
        assert_eq!(now.len(), "1970-01-01T00:00:00Z".len(), "{now}");
        assert!(now.ends_with('Z') && now.as_bytes()[10] == b'T', "{now}");
    }

    #[test]
    fn an_instant_before_1970_is_an_error_not_the_epoch() {
        let before = UNIX_EPOCH - std::time::Duration::from_secs(1);
        let error = utc_rfc3339(before).expect_err("1969 has no stamp");
        assert_eq!(error.duration(), std::time::Duration::from_secs(1));
    }
}
