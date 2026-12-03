//! Date/time formatting without a date crate: UTC, or local time from the system's
//! offset.

const SECS_PER_DAY: i64 = 86_400;

/// `YYYY-MM-DD HH:MM` for a Unix timestamp.
pub fn fmt_time(secs: i64) -> String {
    let (y, m, d) = civil(secs.div_euclid(SECS_PER_DAY));
    let rem = secs.rem_euclid(SECS_PER_DAY);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, rem / 3600, rem % 3600 / 60)
}

/// The current time as `YYYY-MM-DD HH:MM:SS`.
pub fn now_string() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    format!("{}:{:02}", fmt_time(secs), secs.rem_euclid(60))
}

/// `YYYY-MM-DD HH:MM:SS` of `t` in the computer's time zone.
pub fn fmt_local(t: std::time::SystemTime) -> String {
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let local = secs + local_offset(secs);
    format!("{}:{:02}", fmt_time(local), local.rem_euclid(60))
}

/// Seconds the local time zone is ahead of UTC now (Windows: the current bias,
/// daylight saving included).
#[cfg(windows)]
fn local_offset(_secs: i64) -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    /// `GetTimeZoneInformation`'s answer while daylight saving time is on.
    const DAYLIGHT: u32 = 2;
    // SAFETY: the struct is plain data, zeroed is a valid value, and the call only writes it.
    let mut tz: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    let id = unsafe { GetTimeZoneInformation(&mut tz) };
    let extra = if id == DAYLIGHT { tz.DaylightBias } else { tz.StandardBias };
    -i64::from(tz.Bias + extra) * 60
}

/// Seconds the local time zone is ahead of UTC at `secs`.
#[cfg(unix)]
fn local_offset(secs: i64) -> i64 {
    let t = secs as libc::time_t;
    // SAFETY: localtime_r only reads `t` and writes the zeroed `tm` it is given.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&t, &mut tm).is_null() };
    if ok {
        tm.tm_gmtoff as i64
    } else {
        0
    }
}

#[cfg(not(any(windows, unix)))]
fn local_offset(_secs: i64) -> i64 {
    0
}

/// Days since 1970-01-01 to (year, month, day). Howard Hinnant's algorithm.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::{fmt_local, fmt_time, local_offset};

    #[test]
    fn local_time_follows_the_system_offset() {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let shown = fmt_local(at);
        println!("local: {} (offset {}s)", shown, local_offset(1_700_000_000));
        assert_eq!(shown.len(), "2023-11-14 22:13:20".len());
        assert_eq!(local_offset(1_700_000_000) % 60, 0);
    }

    #[test]
    fn formats_known_timestamps() {
        assert_eq!(fmt_time(0), "1970-01-01 00:00");
        assert_eq!(fmt_time(1_700_000_000), "2023-11-14 22:13");
    }
}
