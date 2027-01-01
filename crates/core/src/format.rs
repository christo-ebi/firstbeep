//! Times and bytes in words. Everything on screen is UTC.

pub fn clock(t: f64) -> String {
    let s = t.rem_euclid(86400.0) as u32;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

pub fn clock_ms(t: f64) -> String {
    let ms = (t.rem_euclid(86400.0) * 1000.0).round() as u64;
    format!("{}.{:03}", clock((ms / 1000) as f64), ms % 1000)
}

pub fn hhmm(t: f64) -> String {
    clock(t).chars().take(5).collect()
}

pub fn ago(dt: f64) -> String {
    let s = dt.max(0.0) as u32;
    match s {
        0..=1 => "now".into(),
        2..=59 => format!("{s} s ago"),
        60..=3599 => format!("{} min ago", s / 60),
        _ => format!("{} h ago", s / 3600),
    }
}

/// Length of a time window in words.
pub fn span(s: f64) -> String {
    let s = s.round() as u32;
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, 0, _) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

/// Reads hex bytes, with or without spaces, commas and 0x.
pub fn read_hex(text: &str) -> Result<Vec<u8>, String> {
    let text = text.replace("0x", "").replace("0X", "");
    let digits = text.chars().filter(|c| !c.is_whitespace() && *c != ',');
    let digits: Vec<u8> = digits
        .map(|c| c.to_digit(16).map(|d| d as u8).ok_or_else(|| format!("“{c}” is not a hex digit")))
        .collect::<Result<_, _>>()?;
    if digits.is_empty() {
        return Err("Paste the packet as hex bytes".into());
    }
    let (pairs, rest) = digits.as_chunks::<2>();
    if !rest.is_empty() {
        return Err("Odd number of hex digits".into());
    }
    Ok(pairs.iter().map(|[high, low]| high << 4 | low).collect())
}

/// Days since 1970 for a calendar date, and back (proleptic Gregorian).
fn days_from_date(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn date_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}

/// `2026-12-31T12:30:00`
pub fn stamp(t: f64) -> String {
    let (y, m, d) = date_from_days((t / 86400.0).floor() as i64);
    format!("{y:04}-{m:02}-{d:02}T{}", clock(t))
}

/// Seconds since midnight for `12:30` or `12:30:05`.
pub fn read_clock(s: &str) -> Option<f64> {
    let p: Vec<u32> =
        s.split(':').map(|x| if (1..=2).contains(&x.len()) { x.parse().ok() } else { None }).collect::<Option<_>>()?;
    let (h, m, s) = match p[..] {
        [h, m] => (h, m, 0),
        [h, m, s] => (h, m, s),
        _ => return None,
    };
    (h < 24 && m < 60 && s < 60).then_some((h * 3600 + m * 60 + s) as f64)
}

/// `2026-12-31T12:30:00`, with an optional final Z.
pub fn read_stamp(s: &str) -> Option<f64> {
    let s = s.strip_suffix(['Z', 'z']).unwrap_or(s);
    let (date, time) = s.split_once(['T', 't'])?;
    let day = read_date(date).filter(|day| *day >= 0.0)?;
    Some(day + read_clock(time)?)
}

/// Start of a day such as `2026-12-31`, from 1900 to 2099.
pub fn read_date(s: &str) -> Option<f64> {
    let p: Vec<i64> = s.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d] = p.as_slice().try_into().ok()?;
    // Checked first, so that no later step can overflow.
    if !(1900..2100).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_date(y, m, d);
    // Reject dates such as 31 April, which would roll over.
    (date_from_days(days) == (y, m, d)).then_some(days as f64 * 86400.0)
}

/// Time left until something, such as `9 min 59 s`.
pub fn until(dt: f64) -> String {
    let s = dt.max(0.0).round();
    if s >= 172_800.0 { format!("{} days", (s / 86400.0) as u32) } else { span(s) }
}

/// `10m` as 10 and `m`. The number has only digits, the unit may be missing.
pub fn split_number(text: &str) -> Option<(f64, &str)> {
    let cut = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    let (number, unit) = text.split_at_checked(cut)?;
    Some((number.parse().ok()?, unit.trim()))
}

/// Reads a moment: `05:19:29` or `05:19` in UTC, or `10m ago`. A clock time
/// means its latest occurrence. It must lie inside the recorded history.
pub fn parse_moment(text: &str, now: f64, start: f64) -> Result<f64, String> {
    let s = text.trim().to_lowercase();
    let s = s.trim_end_matches("utc").trim();
    let bad = || "Type a time such as 05:19:29, or 10m ago".to_string();
    let t = if let Some(d) = s.strip_suffix("ago") {
        let d = d.trim();
        let (number, unit) = split_number(d).ok_or_else(bad)?;
        now - number
            * match unit {
                "s" | "sec" => 1.0,
                "m" | "min" => 60.0,
                "h" => 3600.0,
                _ => return Err(bad()),
            }
    } else {
        let t = (now / 86400.0).floor() * 86400.0 + read_clock(s).ok_or_else(bad)?;
        if t > now { t - 86400.0 } else { t }
    };
    if t < start { Err(format!("Data starts at {} UTC", clock(start))) } else { Ok(t.floor().max(start)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip_and_reject_impossible_ones() {
        for t in ["1970-01-01T00:00:00", "2024-02-29T23:59:59", "2026-12-31T12:30:05", "2099-12-31T00:00:00"] {
            assert_eq!(stamp(read_stamp(t).unwrap()), t);
        }
        assert_eq!(read_stamp("2026-12-30T00:00:00Z"), Some(1_798_588_800.0));
        for t in [
            "2026-02-29T00:00:00",
            "2026-04-31T00:00",
            "2026-13-01T00:00",
            "2026-12-31",
            "2026-12-31T25:00",
            "x-y-zT1:1",
        ] {
            assert_eq!(read_stamp(t), None, "{t}");
        }
    }

    #[test]
    fn moments() {
        let day = 1_798_588_800.0; // midnight UTC
        let now = day + 600.0;
        let start = now - 3600.0;
        assert_eq!(parse_moment("00:05:30", now, start), Ok(day + 330.0));
        assert_eq!(parse_moment(" 0:05 utc", now, start), Ok(day + 300.0));
        // Just before midnight belongs to yesterday.
        assert_eq!(parse_moment("23:59:00", now, start), Ok(day - 60.0));
        assert_eq!(parse_moment("10m ago", now, start), Ok(day));
        assert_eq!(parse_moment("90 s ago", now, start), Ok(now - 90.0));
        assert!(parse_moment("12:00", now, start).unwrap_err().starts_with("Data starts"));
        for s in ["", "ago", "5", "25:00", "1:2:3:4", "aa:bb", "10 ago", "é", "001:02"] {
            assert!(parse_moment(s, now, start).unwrap_err().starts_with("Type a time"), "{s}");
        }
    }
}
