use firstbeep_core::mission::{App, Contents, Origin, Param, Report, Subsystem, messages, packets};
use firstbeep_core::proto::TelemetryPacket;
use firstbeep_core::source::{Crossing, Received};
use firstbeep_core::wire;

use super::Simulator;

impl Simulator {
    pub(super) fn is_online(&self, subsystem: Subsystem, t: f64) -> bool {
        subsystem.origin != Origin::Absent && t >= self.offline_until[subsystem]
    }

    /// Makes the values of one second and sends the reports that are due.
    pub(super) fn send_telemetry(&mut self, t: f64) {
        // What is worked out on the ground is in no packet.
        for (i, param) in Param::all().filter(|param| param.formula.is_none()).enumerate() {
            if !self.is_frozen(param) {
                self.values[param] = self.next_value(param, i as f64, t);
            }
        }
        let values = self.values.clone();
        for (i, app) in App::all().enumerate() {
            if !self.is_online(app.subsystem, t) {
                continue;
            }
            for report in Report::all().filter(|r| r.app == app) {
                // Apps take turns with their slower reports.
                if (t as u64 + i as u64).is_multiple_of(self.periods[report].into()) {
                    let sent = match report.contents {
                        Contents::Values { slots, .. } => wire::encode_values(slots, |p| values[p]),
                        Contents::Block { bytes, changes } => self.block(bytes, changes),
                        // The demo has none.
                        Contents::Text => vec![],
                    };
                    self.send_report(report, &sent, t);
                }
            }
        }
    }

    /// Moves a value towards its target, with a slow swing and some noise.
    fn next_value(&mut self, param: Param, phase: f64, t: f64) -> f64 {
        let (target, tau) = self.drift_of(param).unwrap_or((self.target[param], param.tau));
        let step = if tau > 0.0 { 1.0 - (-1.0 / tau).exp() } else { 1.0 };
        self.level[param] += (target - self.level[param]) * step;
        let phase = phase * 1.7;
        let wave = 0.6 * (t / 97.0 + phase).sin() + 0.4 * (t / 41.0 + phase * 2.0).sin();
        let value = self.level[param] + param.swing * wave + param.noise * (self.random.next() * 2.0 - 1.0);
        if param.eng == "%" { value.clamp(0.0, 100.0) } else { value }
    }

    /// Made-up bytes for a report that is not taken apart.
    fn block(&mut self, bytes: u16, changes: bool) -> Vec<u8> {
        let byte = |i: u16| if changes { self.random.below(256) as u8 } else { i.wrapping_mul(31) as u8 };
        (0..bytes).map(byte).collect()
    }

    fn send_report(&mut self, report: Report, values: &[u8], t: f64) {
        let (accepted, refused) = self.counters[report.app];
        let data = [messages::report_prefix(accepted, refused).as_slice(), values].concat();
        let key = messages::report_key(report);
        let count = self.take_count(key.apid);
        let luck = self.random.next();
        let (lost, damaged) = self.losses();
        // Without a checksum in the packet, the frame around it is checked, and
        // a damaged one never gets here.
        let is_lost = luck < lost || (luck < lost + damaged && !packets().capabilities().telemetry_checksum);
        let packet = packets().encode_telemetry(&TelemetryPacket { key, count, time: t, data: &data });
        let Some(mut bytes) = packet.ok().filter(|_| !is_lost) else { return };
        if luck < lost + damaged {
            self.damage(&mut bytes, values.len());
        }
        self.outbox.push(Received { t, what: Crossing::Telemetry, bytes });
    }

    /// Changes some bits among the values. Mostly one or two, sometimes more.
    fn damage(&mut self, packet: &mut [u8], values: usize) {
        const PATTERNS: [[u8; 2]; 4] = [[0x24, 0], [0x10, 0], [0xA7, 0x5B], [0x02, 0]];
        const CHECKSUM: usize = 2;
        let first = packet.len().saturating_sub(values + CHECKSUM);
        let at = first + self.random.below(values.saturating_sub(1));
        let pattern = PATTERNS.get(self.random.below(PATTERNS.len())).copied().unwrap_or([1, 0]);
        packet.iter_mut().skip(at).zip(pattern).for_each(|(byte, mask)| *byte ^= mask);
    }
}
