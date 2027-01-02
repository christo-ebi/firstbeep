//! How one value stands in a packet: its type, size, byte order and scale.

/// Largest whole number that an `f64` holds exactly.
const EXACT: f64 = 9_007_199_254_740_992.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NumberKind {
    Unsigned,
    Signed,
    Float,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Encoding {
    pub kind: NumberKind,
    /// 1 to 64. A number of less than 8 bits shares its byte with others.
    pub bits: u8,
    /// Lowest byte first. Only for whole bytes.
    pub little: bool,
    /// Value = number in the packet × scale + offset.
    pub scale: f64,
    pub offset: f64,
}

impl Encoding {
    /// Reads names such as `u16`, `i8`, `f32`, `u3`.
    pub fn named(name: &str) -> Option<Encoding> {
        let kind = match name.as_bytes().first()? {
            b'u' => NumberKind::Unsigned,
            b'i' => NumberKind::Signed,
            b'f' => NumberKind::Float,
            _ => return None,
        };
        let digits = name.get(1..)?;
        let bits: u8 = digits.parse().ok().filter(|_| !digits.starts_with(['0', '+']))?;
        let is_valid = match kind {
            NumberKind::Float => bits == 32 || bits == 64,
            _ => (1..=64).contains(&bits),
        };
        is_valid.then_some(Encoding { kind, bits, little: false, scale: 1.0, offset: 0.0 })
    }

    pub fn is_whole_bytes(self) -> bool {
        self.bits.is_multiple_of(8)
    }

    /// Whole numbers without a scale, which are written without a fraction.
    pub fn is_whole_number(self) -> bool {
        self.kind != NumberKind::Float && self.scale == 1.0 && self.offset == 0.0
    }

    /// Lowest and highest whole number that fits, exactly.
    pub fn whole_range(self) -> (i128, i128) {
        match self.kind {
            NumberKind::Signed => (-(1 << (self.bits - 1)), (1 << (self.bits - 1)) - 1),
            NumberKind::Unsigned | NumberKind::Float => (0, (1 << self.bits) - 1),
        }
    }

    /// Lowest and highest value that fits.
    pub fn range(self) -> (f64, f64) {
        let (low, high) = match self.kind {
            NumberKind::Float if self.bits == 32 => (f64::from(f32::MIN), f64::from(f32::MAX)),
            NumberKind::Float => (f64::MIN, f64::MAX),
            NumberKind::Unsigned => (0.0, 2f64.powi(self.bits.into()) - 1.0),
            NumberKind::Signed => {
                let half = 2f64.powi(i32::from(self.bits) - 1);
                (-half, half - 1.0)
            }
        };
        let (a, b) = (low * self.scale + self.offset, high * self.scale + self.offset);
        (a.min(b), a.max(b))
    }

    /// Reads a value that starts at a bit of `bytes`, counted from the highest
    /// bit of the first byte. None if the bytes end before it does.
    pub fn read(self, bytes: &[u8], bit: usize) -> Option<f64> {
        let raw = self.read_bits(bytes, bit)?;
        let number = match self.kind {
            // With a scale, the exact number is what counts.
            NumberKind::Float if self.bits == 32 && self.scale == 1.0 && self.offset == 0.0 => {
                shortest(f32::from_bits(raw as u32))
            }
            NumberKind::Float if self.bits == 32 => f64::from(f32::from_bits(raw as u32)),
            NumberKind::Float => f64::from_bits(raw),
            NumberKind::Unsigned => raw as f64,
            NumberKind::Signed => {
                let unused = 64 - u32::from(self.bits);
                ((raw << unused) as i64 >> unused) as f64
            }
        };
        Some(number * self.scale + self.offset)
    }

    /// The same for a whole number, with all its digits: an `f64` has only 53 bits.
    pub fn read_whole(self, bytes: &[u8], bit: usize) -> Option<i128> {
        let raw = self.read_bits(bytes, bit).filter(|_| self.is_whole_number())?;
        let unused = 64 - u32::from(self.bits);
        Some(if self.kind == NumberKind::Signed { ((raw << unused) as i64 >> unused).into() } else { raw.into() })
    }

    /// How far beyond a limit a value can be only because numbers are kept in binary:
    /// 3 × 0.1 is a little more than 0.3. Much less than one step of the value.
    pub fn slack(self, limit: f64) -> f64 {
        let rounding = 4.0 * f64::EPSILON * limit.abs();
        match self.kind {
            NumberKind::Float if self.scale == 1.0 && self.offset == 0.0 => 0.0,
            NumberKind::Float => rounding,
            NumberKind::Unsigned | NumberKind::Signed => rounding.max(self.scale.abs() * 1e-6),
        }
    }

    fn read_bits(self, bytes: &[u8], bit: usize) -> Option<u64> {
        if self.little {
            let whole = bytes.get(bit / 8..)?.get(..usize::from(self.bits / 8))?;
            return Some(whole.iter().rev().fold(0, |raw, byte| raw << 8 | u64::from(*byte)));
        }
        if self.is_whole_bytes() && bit.is_multiple_of(8) {
            let whole = bytes.get(bit / 8..)?.get(..usize::from(self.bits / 8))?;
            return Some(whole.iter().fold(0, |raw, byte| raw << 8 | u64::from(*byte)));
        }
        (bit..bit + usize::from(self.bits)).try_fold(0, |raw, at| {
            let byte = bytes.get(at / 8)?;
            Some(raw << 1 | u64::from(byte >> (7 - at % 8) & 1))
        })
    }

    /// Writes a value at a bit of `bytes`. Bytes that are missing are added. A
    /// value that does not fit becomes the nearest one that does.
    pub fn write(self, value: f64, bytes: &mut Vec<u8>, bit: usize) {
        let number = (value - self.offset) / self.scale;
        let raw = match self.kind {
            NumberKind::Float if self.bits == 32 => u64::from((number as f32).to_bits()),
            NumberKind::Float => number.to_bits(),
            // Converting to a whole number stops at its limits.
            NumberKind::Unsigned => (number.round() as u64).min(u64::MAX >> (64 - u32::from(self.bits))),
            NumberKind::Signed => {
                let highest = i64::MAX >> (64 - u32::from(self.bits));
                (number.round() as i64).clamp(-highest - 1, highest) as u64
            }
        };
        self.write_bits(raw, bytes, bit);
    }

    /// Writes a whole number with all its digits. It has to be within
    /// [`Self::whole_range`].
    pub fn write_whole(self, value: i128, bytes: &mut Vec<u8>, bit: usize) {
        self.write_bits(value as u64, bytes, bit);
    }

    fn write_bits(self, raw: u64, bytes: &mut Vec<u8>, bit: usize) {
        let end = (bit + usize::from(self.bits)).div_ceil(8);
        if bytes.len() < end {
            bytes.resize(end, 0);
        }
        let count = usize::from(self.bits);
        for i in 0..count {
            // Position in the packet of the i-th bit from the top.
            let at = if self.little { bit + (count / 8 - 1 - i / 8) * 8 + i % 8 } else { bit + i };
            if raw >> (count - 1 - i) & 1 == 1
                && let Some(byte) = bytes.get_mut(at / 8)
            {
                *byte |= 0x80 >> (at % 8);
            }
        }
    }

    /// Whether a whole number is held exactly while it is worked with.
    pub fn is_exact(value: f64) -> bool {
        value.abs() <= EXACT
    }
}

/// The number that someone meant by 32 bits: 4.85, not 4.849999904632568. So it can be
/// compared with a limit that is written as 4.85.
fn shortest(value: f32) -> f64 {
    // The very smallest have less than a digit, and would be changed.
    if value.fract() == 0.0 || !value.is_normal() {
        return f64::from(value);
    }
    value.to_string().parse().unwrap_or(f64::from(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(name: &str, value: f64) -> Vec<u8> {
        let mut bytes = vec![];
        Encoding::named(name).unwrap().write(value, &mut bytes, 0);
        bytes
    }

    #[test]
    fn values_match_bytes_worked_out_by_hand() {
        assert_eq!(written("u16", 258.0), [1, 2]);
        assert_eq!(written("i16", -2.0), [0xFF, 0xFE]);
        assert_eq!(written("f32", 1.0), [0x3F, 0x80, 0, 0]);
        assert_eq!(written("u3", 5.0), [0b1010_0000]);
        let little = Encoding { little: true, ..Encoding::named("u32").unwrap() };
        let mut bytes = vec![];
        little.write(66_051.0, &mut bytes, 0);
        assert_eq!(bytes, [3, 2, 1, 0]);
    }

    #[test]
    fn values_read_back_wherever_they_start() {
        for (name, value) in
            [("u1", 1.0), ("u7", 99.0), ("i5", -11.0), ("u12", 4000.0), ("i24", -70_000.0), ("f64", 0.1)]
        {
            for bit in [0, 3, 8, 13] {
                let encoding = Encoding::named(name).unwrap();
                let mut bytes = vec![];
                encoding.write(value, &mut bytes, bit);
                assert_eq!(encoding.read(&bytes, bit), Some(value), "{name} at {bit}");
                assert_eq!(encoding.read(&bytes, bit + 8), None);
            }
        }
    }

    #[test]
    fn scaled_values_stay_inside_their_type() {
        let volts = Encoding { scale: 0.001, ..Encoding::named("u16").unwrap() };
        let mut bytes = vec![];
        volts.write(28.1, &mut bytes, 0);
        assert_eq!(bytes, 28_100u16.to_be_bytes());
        assert!((volts.read(&bytes, 0).unwrap() - 28.1).abs() < 1e-9);
        assert_eq!(volts.range(), (0.0, 65.535));
        let mut bytes = vec![];
        volts.write(1e9, &mut bytes, 0);
        assert_eq!(bytes, [0xFF, 0xFF]);
        assert_eq!((written("i8", 900.0), written("u8", -4.0), written("u8", f64::NAN)), (vec![127], vec![0], vec![0]));
    }

    #[test]
    fn unknown_types_are_refused() {
        for name in ["", "u", "u0", "u65", "f16", "x8", "u08", "u+8", "ü8", "u8 "] {
            assert_eq!(Encoding::named(name), None, "{name}");
        }
    }
}
