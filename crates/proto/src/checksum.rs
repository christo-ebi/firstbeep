//! Checksums, and finding what broke a packet.

/// CRC-16-CCITT, as CCSDS and PUS use it. Over a whole packet including its
/// checksum the result is zero.
pub fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |mut crc, byte| {
        crc ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            crc = shift(crc);
        }
        crc
    })
}

fn shift(crc: u16) -> u16 {
    if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 }
}

/// The cFE command checksum: all bytes combined with XOR, starting from 0xFF.
/// Over a whole command including its checksum the result is zero.
pub fn xor8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0xFF, |sum, byte| sum ^ byte)
}

/// Longest packet that is searched for damage.
const MAX_SEARCHED: usize = 4095;

/// Finds the bits that broke a packet ending in a CRC-16.
///
/// The CRC is linear, so each flipped bit leaves its own trace. This looks for
/// one bit, then two bits less than a byte apart, and answers only when a
/// single place fits. Bits count from the start, highest first.
pub fn find_damage(packet: &[u8]) -> Option<Vec<usize>> {
    let trace = crc16(packet);
    if trace == 0 || packet.len() > MAX_SEARCHED {
        return None;
    }
    // What flipping each bit alone would leave, starting from the last bit.
    let mut traces: Vec<u16> =
        std::iter::successors(Some(0x1021), |t| Some(shift(*t))).take(packet.len() * 8).collect();
    traces.reverse();
    if let Some(bit) = traces.iter().position(|t| *t == trace) {
        return Some(vec![bit]);
    }
    let mut pairs = traces.iter().enumerate().flat_map(|(first, a)| {
        let after = traces.iter().enumerate().skip(first + 1).take(7);
        after.filter(move |(_, b)| a ^ *b == trace).map(move |(second, _)| vec![first, second])
    });
    let found = pairs.next()?;
    pairs.next().is_none().then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet() -> Vec<u8> {
        let mut packet: Vec<u8> = (0..46).collect();
        packet.extend(crc16(&packet).to_be_bytes());
        packet
    }

    #[test]
    fn known_checksums() {
        // The usual check value of CRC-16-CCITT-FALSE.
        assert_eq!(crc16(b"123456789"), 0x29B1);
        assert_eq!(crc16(&packet()), 0);
        // cFE NOOP to message 0x1806: function code 0, then the checksum.
        assert_eq!(xor8(&[0x18, 0x06, 0xC0, 0x00, 0x00, 0x01, 0x00]), 0x20);
    }

    #[test]
    fn flipped_bits_are_located() {
        let good = packet();
        assert_eq!(find_damage(&good), None);
        let mut found = 0;
        for i in 0..good.len() * 8 {
            let mut broken = good.clone();
            broken[i / 8] ^= 0x80 >> (i % 8);
            assert_eq!(find_damage(&broken), Some(vec![i]));
            if i + 3 < good.len() * 8 {
                broken[(i + 3) / 8] ^= 0x80 >> ((i + 3) % 8);
                // Never a wrong place: the right one, or no answer.
                let damage = find_damage(&broken);
                assert!(damage.is_none() || damage == Some(vec![i, i + 3]));
                found += usize::from(damage.is_some());
            }
        }
        assert!(found > good.len() * 7, "{found}");
    }
}
