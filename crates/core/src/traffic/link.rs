//! What the link adds around the packets: transfer frames and coding.
//!
//! Sources: CCSDS 132.0-B (TM frames), 131.0-B (Reed-Solomon, sync marker),
//! 232.0-B and 231.0-B (TC frames and CLTU).

/// Error correction of the downlink.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coding {
    None,
    /// Reed-Solomon (255,223): 32 check bytes for every 223.
    ReedSolomon,
    /// Reed-Solomon, then a convolutional code that doubles every bit.
    Concatenated,
}

impl Coding {
    pub const ALL: [Coding; 3] = [Coding::None, Coding::ReedSolomon, Coding::Concatenated];

    pub fn label(self) -> &'static str {
        match self {
            Coding::None => "None",
            Coding::ReedSolomon => "Reed-Solomon",
            Coding::Concatenated => "Reed-Solomon + convolutional",
        }
    }
}

const FRAME_HEADER: u32 = 6;
const SYNC_MARKER: f64 = 4.0;
/// Data bytes in one Reed-Solomon code word, and its whole length.
const RS_DATA: u32 = 223;
const RS_WORD: f64 = 255.0;

/// The radio link that packets are to go over.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LinkProfile {
    pub name: &'static str,
    /// Bits per second on the channel, with everything.
    pub channel_rate: f64,
    pub frame_length: u32,
    /// Bytes at the end of a frame: 2 for a CRC and 4 for the control field.
    pub frame_trailer: u32,
    pub coding: Coding,
    /// Minutes of contact in one pass, and passes per day.
    pub pass_minutes: f64,
    pub passes_per_day: f64,
}

impl LinkProfile {
    pub const PRESETS: [LinkProfile; 2] = [
        LinkProfile {
            name: "CCSDS TM + Reed-Solomon",
            channel_rate: 2_000_000.0,
            frame_length: 1115,
            frame_trailer: 2,
            coding: Coding::ReedSolomon,
            pass_minutes: 8.0,
            passes_per_day: 4.0,
        },
        LinkProfile {
            name: "F´ default frames",
            channel_rate: 1_000_000.0,
            frame_length: 1024,
            frame_trailer: 2,
            coding: Coding::None,
            pass_minutes: 8.0,
            passes_per_day: 4.0,
        },
    ];

    /// Bytes for packets in one frame.
    fn frame_data(&self) -> f64 {
        f64::from(self.frame_length.saturating_sub(FRAME_HEADER + self.frame_trailer))
    }

    /// Bytes on the channel for one frame.
    fn channel_frame(&self) -> f64 {
        let words = f64::from(self.frame_length) / f64::from(RS_DATA);
        match self.coding {
            Coding::None => f64::from(self.frame_length) + SYNC_MARKER,
            // A shorter frame still needs all check bytes of its last word.
            Coding::ReedSolomon => {
                f64::from(self.frame_length) + words.ceil() * (RS_WORD - f64::from(RS_DATA)) + SYNC_MARKER
            }
            Coding::Concatenated => 2.0 * LinkProfile { coding: Coding::ReedSolomon, ..*self }.channel_frame(),
        }
    }

    /// Bits per second left for packets.
    pub fn packet_rate(&self) -> f64 {
        self.channel_rate * self.frame_data() / self.channel_frame()
    }

    /// Whether the numbers make sense.
    pub fn is_valid(&self) -> bool {
        let is_positive = |n: f64| n.is_finite() && n > 0.0;
        is_positive(self.channel_rate)
            && self.frame_data() > 0.0
            && self.frame_length <= 2048
            && self.pass_minutes >= 0.0
            && self.passes_per_day >= 0.0
            && self.pass_minutes * self.passes_per_day <= 1440.0
    }

    /// Whether a load fits. `live` is in bit/s, `stored_per_day` in bytes.
    pub fn budget(&self, live: f64, stored_per_day: f64) -> LinkBudget {
        let capacity = self.packet_rate();
        let spare = (capacity - live).max(0.0);
        let per_pass = spare * self.pass_minutes * 60.0 / 8.0;
        LinkBudget {
            capacity,
            load: live / capacity.max(1.0),
            spare,
            on_channel: live * self.channel_frame() / self.frame_data().max(1.0),
            stored_per_pass: per_pass,
            passes_needed: if stored_per_day <= 0.0 {
                Some(0.0)
            } else {
                (per_pass > 0.0).then(|| stored_per_day / per_pass)
            },
        }
    }
}

/// How a load fits on a link.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LinkBudget {
    /// Bits per second for packets.
    pub capacity: f64,
    /// Share of it that live telemetry uses.
    pub load: f64,
    pub spare: f64,
    /// Bits per second that live telemetry takes on the channel, with frames
    /// and coding.
    pub on_channel: f64,
    /// Bytes from on-board storage that fit in one pass, beside the live data.
    pub stored_per_pass: f64,
    /// Passes per day to bring down a day's storage. None if it never fits.
    pub passes_needed: Option<f64>,
}

/// What one command takes on the uplink.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UplinkFrame {
    pub packet: u32,
    /// The packet in a TC transfer frame.
    pub frame: u32,
    /// The frame as a CLTU, which is what is sent.
    pub on_channel: u32,
}

impl UplinkFrame {
    const FRAME_HEADER: u32 = 5;
    const FRAME_CRC: u32 = 2;
    /// A CLTU begins with 2 bytes and ends with 8, and sends 8 for every 7.
    const START: u32 = 2;
    const TAIL: u32 = 8;
    const LONGEST: u32 = 1024;

    /// None if the command does not fit into one frame.
    pub fn of(packet: u32) -> Option<UplinkFrame> {
        let frame = packet + UplinkFrame::FRAME_HEADER + UplinkFrame::FRAME_CRC;
        let on_channel = UplinkFrame::START + frame.div_ceil(7) * 8 + UplinkFrame::TAIL;
        (frame <= UplinkFrame::LONGEST).then_some(UplinkFrame { packet, frame, on_channel })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_matches_a_calculation_by_hand() {
        let [reed_solomon, fprime] = LinkProfile::PRESETS;
        // 1115 bytes hold 1107 of packets, and need 5 x 32 check bytes and 4 for
        // the marker: 2 Mbit/s x 1107 / 1279.
        assert_eq!(reed_solomon.packet_rate().round(), 1_731_040.0);
        assert_eq!(fprime.packet_rate().round(), (1e6f64 * 1016.0 / 1028.0).round());
        let both = LinkProfile { coding: Coding::Concatenated, ..reed_solomon };
        assert_eq!((both.packet_rate() * 2.0).round(), 1_731_040.0);
        assert!(LinkProfile::PRESETS.iter().all(LinkProfile::is_valid));
        assert!(!LinkProfile { frame_length: 8, ..fprime }.is_valid());
    }

    #[test]
    fn stored_data_waits_for_spare_capacity() {
        let link = LinkProfile { channel_rate: 1028.0, ..LinkProfile::PRESETS[1] };
        let budget = link.budget(16.0, 120_000.0);
        // 1000 bit/s are spare for 480 s: 60 kB in each pass.
        assert_eq!((budget.capacity.round(), budget.stored_per_pass.round()), (1016.0, 60_000.0));
        assert_eq!(budget.passes_needed.map(f64::round), Some(2.0));
        assert_eq!(link.budget(2000.0, 1.0).passes_needed, None);
        assert_eq!(link.budget(2000.0, 0.0).passes_needed, Some(0.0));
    }

    #[test]
    fn a_short_command_grows_a_lot_on_the_way_up() {
        // 13 bytes, 20 in a frame, three blocks of 8, and 10 around them.
        assert_eq!(UplinkFrame::of(13), Some(UplinkFrame { packet: 13, frame: 20, on_channel: 34 }));
        assert_eq!(UplinkFrame::of(5000), None);
    }
}
