//! Time codes. Everywhere else, time is in seconds since 1970, UTC.

const DAY: f64 = 86_400.0;
/// 1958, the CCSDS epoch.
pub const EPOCH_1958: f64 = -4383.0 * DAY;
/// First byte of a CDS time with 16-bit days and milliseconds.
const CDS_SHORT: u8 = 0x40;

/// How a mission writes time in its PUS packets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TimeFormat {
    /// CCSDS day-segmented: 16-bit days since the epoch, then milliseconds of
    /// the day. `preamble` is the byte in front that names the format.
    Cds { epoch: f64, preamble: bool },
    /// One number of `len` bytes that counts units of `tick` seconds since the
    /// epoch. CCSDS unsegmented time (CUC) is such a number.
    Count { epoch: f64, len: u8, tick: f64 },
}

impl TimeFormat {
    pub const DEFAULT: TimeFormat = TimeFormat::Cds { epoch: EPOCH_1958, preamble: true };

    /// CCSDS unsegmented time: bytes of whole seconds, then bytes of a fraction.
    pub fn cuc(coarse: u8, fine: u8, epoch: f64) -> TimeFormat {
        TimeFormat::Count { epoch, len: coarse + fine, tick: 256f64.powi(-i32::from(fine)) }
    }

    /// Bytes it takes.
    pub const fn bytes(self) -> usize {
        match self {
            TimeFormat::Cds { preamble, .. } => 6 + preamble as usize,
            TimeFormat::Count { len, .. } => len as usize,
        }
    }

    pub fn write(self, t: f64) -> Vec<u8> {
        match self {
            TimeFormat::Cds { epoch, preamble } => {
                let t = t - epoch;
                let days = (t / DAY).floor();
                let ms = (((t - days * DAY) * 1000.0) as u32).to_be_bytes();
                let head = if preamble { &[CDS_SHORT][..] } else { &[] };
                [head, &(days as u16).to_be_bytes(), &ms].concat()
            }
            TimeFormat::Count { epoch, len, tick } => {
                let bytes = (((t - epoch) / tick).max(0.0) as u64).to_be_bytes();
                bytes.iter().skip(bytes.len().saturating_sub(usize::from(len))).copied().collect()
            }
        }
    }

    pub fn read(self, bytes: &[u8]) -> Option<f64> {
        match self {
            TimeFormat::Cds { epoch, preamble } => {
                let rest = if preamble { bytes.strip_prefix(&[CDS_SHORT])? } else { bytes };
                let [x, y, a, b, c, d] = *rest.first_chunk::<6>()?;
                let (days, ms) = (f64::from(u16::from_be_bytes([x, y])), f64::from(u32::from_be_bytes([a, b, c, d])));
                Some(epoch + days * DAY + ms / 1000.0)
            }
            TimeFormat::Count { epoch, len, tick } => {
                let count = bytes.get(..usize::from(len))?.iter().fold(0u64, |n, byte| n << 8 | u64::from(*byte));
                Some(epoch + count as f64 * tick)
            }
        }
    }
}

/// 1980, the default epoch of cFE time. Leap seconds are not counted; a mission
/// that keeps TAI on board adds its offset.
pub const EPOCH_1980: f64 = 3652.0 * DAY;
pub const CFE_LEN: usize = 6;

/// cFE telemetry time: 32-bit seconds, then 16 bits of a second.
pub fn cfe(t: f64, epoch: f64) -> [u8; CFE_LEN] {
    let t = (t - epoch).max(0.0);
    let [a, b, c, d] = (t as u32).to_be_bytes();
    let [x, y] = ((t.fract() * 65_536.0) as u16).to_be_bytes();
    [a, b, c, d, x, y]
}

pub fn read_cfe(bytes: &[u8], epoch: f64) -> Option<f64> {
    let [a, b, c, d, x, y] = *bytes.first_chunk::<CFE_LEN>()?;
    let fraction = f64::from(u16::from_be_bytes([x, y])) / 65_536.0;
    Some(epoch + f64::from(u32::from_be_bytes([a, b, c, d])) + fraction)
}

pub const FPRIME_LEN: usize = 11;

/// F´ time: base (2 is workstation time), context, seconds and microseconds.
pub fn fprime(t: f64) -> [u8; FPRIME_LEN] {
    let [a, b, c, d] = (t.max(0.0) as u32).to_be_bytes();
    let [w, x, y, z] = ((t.max(0.0).fract() * 1e6) as u32).to_be_bytes();
    [0, 2, 0, a, b, c, d, w, x, y, z]
}

pub fn read_fprime(bytes: &[u8]) -> Option<f64> {
    let [_, _, _, a, b, c, d, w, x, y, z] = *bytes.first_chunk::<FPRIME_LEN>()?;
    let micros = u32::from_be_bytes([w, x, y, z]);
    (micros < 1_000_000).then(|| f64::from(u32::from_be_bytes([a, b, c, d])) + f64::from(micros) / 1e6)
}

/// `12:30:05.250`, for field values.
/// With its date: a clock on board that is days off, or counts from another year, looks
/// right without it.
pub(crate) fn clock_ms(t: f64) -> String {
    let ms = (t * 1000.0).round();
    let (day, ms) = ((ms / (DAY * 1000.0)).floor(), ms.rem_euclid(DAY * 1000.0) as u64);
    let s = ms / 1000;
    let (year, month, day) = date(day as i64);
    let clock = format!("{:02}:{:02}:{:02}.{:03}", s / 3600, s / 60 % 60, s % 60, ms % 1000);
    format!("{year:04}-{month:02}-{day:02} {clock} UTC")
}

/// Year, month and day of a day since 1970, in the calendar of today.
fn date(days: i64) -> (i64, i64, i64) {
    // Years begin in March here, so that the day of a leap year comes last.
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let number = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + i64::from(number <= 2), number, day - (153 * month + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_shown_with_its_date() {
        // Compared with GNU date.
        for (t, text) in [
            (1_798_588_799.999_6, "2026-12-30 00:00:00.000 UTC"),
            (951_782_400.5, "2000-02-29 00:00:00.500 UTC"),
            (4_107_542_400.0, "2100-03-01 00:00:00.000 UTC"),
            (-378_691_200.0, "1958-01-01 00:00:00.000 UTC"),
        ] {
            assert_eq!(clock_ms(t), text);
        }
    }

    #[test]
    fn times_round_trip() {
        let t = 1_798_621_200.5;
        assert_eq!(read_cfe(&cfe(t, EPOCH_1980), EPOCH_1980), Some(t));
        assert_eq!(read_fprime(&fprime(t)), Some(t));
        assert_eq!(clock_ms(t), "2026-12-30 09:00:00.500 UTC");
        assert_eq!((read_cfe(&[0; 5], 0.0), read_fprime(&[0xFF; 11])), (None, None));
        let formats = [
            TimeFormat::DEFAULT,
            TimeFormat::Cds { epoch: 0.0, preamble: false },
            TimeFormat::cuc(4, 0, EPOCH_1980),
            TimeFormat::cuc(4, 2, EPOCH_1980),
            TimeFormat::Count { epoch: EPOCH_1980, len: 4, tick: 0.5 },
        ];
        for format in formats {
            let bytes = format.write(t);
            assert_eq!(bytes.len(), format.bytes());
            let step = if format == TimeFormat::cuc(4, 0, EPOCH_1980) { 1.0 } else { 0.001 };
            assert!((format.read(&bytes).unwrap() - t).abs() < step, "{format:?}");
            assert_eq!(format.read(&[0x40]), None);
        }
    }

    #[test]
    fn times_match_bytes_worked_out_by_hand() {
        // 25,200 days after 1958 is 2026-12-30. One hour is 3,600,000 ms.
        let t = EPOCH_1958 + 25_200.0 * DAY + 3600.0;
        assert_eq!(TimeFormat::DEFAULT.write(t), [0x40, 0x62, 0x70, 0x00, 0x36, 0xEE, 0x80]);
        assert_eq!(TimeFormat::cuc(4, 1, 0.0).write(258.5), [0, 0, 1, 2, 0x80]);
    }
}
